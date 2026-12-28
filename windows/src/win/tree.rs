use super::*;
use windows::Win32::System::Variant::{VT_BOOL, VT_I4};

fn kind(t: i32) -> &'static str {
    match t {
        50000 | 50031 => "button",
        50002 => "checkbox",
        50003 => "combo",
        50004 => "field",
        50005 => "link",
        50006 => "image",
        50007 | 50034 => "item",
        50009..=50011 => "menu",
        50013 => "radio",
        50014..=50016 => "slider",
        50019 => "tab",
        50020 => "text",
        50024 => "item",
        50029 => "row",
        50030 => "document",
        50035 => "cell",
        _ => "group",
    }
}
unsafe fn cache(
    ui: &IUIAutomation2,
    explorer: bool,
) -> windows::core::Result<IUIAutomationCacheRequest> {
    let c = ui.CreateCacheRequest()?;
    c.SetTreeScope(TreeScope_Subtree)?;
    let controls = ui.ControlViewCondition()?;
    if explorer {
        // Ask Explorer to omit rows outside the viewport before marshalling their properties.
        let visible = ui.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
        c.SetTreeFilter(&ui.CreateAndCondition(&controls, &visible)?)?;
    } else {
        c.SetTreeFilter(&controls)?;
    }
    for p in [
        UIA_IsInvokePatternAvailablePropertyId,
        UIA_IsScrollPatternAvailablePropertyId,
        UIA_ControlTypePropertyId,
        UIA_NamePropertyId,
        UIA_IsPasswordPropertyId,
        UIA_IsEnabledPropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_HasKeyboardFocusPropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_ValueValuePropertyId,
        UIA_ValueIsReadOnlyPropertyId,
        UIA_ToggleToggleStatePropertyId,
        UIA_SelectionItemIsSelectedPropertyId,
        UIA_ExpandCollapseExpandCollapseStatePropertyId,
    ] {
        c.AddProperty(p)?;
    }
    // Only Value needs a pattern object (distinguish missing from read-only).
    // State comes from the properties already in the same subtree snapshot.
    c.AddPattern(UIA_ValuePatternId)?;
    Ok(c)
}
unsafe fn flag(el: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> bool {
    el.GetCachedPropertyValueEx(id, true)
        .is_ok_and(|v| v.vt() == VT_BOOL && bool::try_from(&v) == Ok(true))
}
unsafe fn describe_item(el: &IUIAutomationElement, depth: u16) -> Item {
    let kind = kind(el.CachedControlType().map_or(-1, |t| t.0));
    let password = el.CachedIsPassword().map_or(true, |v| v.as_bool());
    let name = if password {
        String::new()
    } else {
        String::from_utf16_lossy(&el.CachedName().unwrap_or_default())
    };
    let v = el
        .GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        .ok();
    let value = if password {
        String::new()
    } else {
        String::from_utf16_lossy(
            &v.as_ref()
                .and_then(|v| v.CachedValue().ok())
                .unwrap_or_default(),
        )
    };
    let writes = v.as_ref().map_or(kind == "field", |v| {
        v.CachedIsReadOnly().is_ok_and(|r| !r.as_bool())
    });
    // Suppress UIA defaults: an unsupported toggle must not appear as Off.
    let state_code = |id| {
        el.GetCachedPropertyValueEx(id, true)
            .ok()
            .filter(|v| v.vt() == VT_I4)
            .and_then(|v| i32::try_from(&v).ok())
    };
    let state = if let Some(t) = state_code(UIA_ToggleToggleStatePropertyId) {
        match t {
            0 => "off",
            1 => "on",
            _ => "mixed",
        }
    } else if let Some(t) = state_code(UIA_ExpandCollapseExpandCollapseStatePropertyId) {
        match t {
            0 => "closed",
            1 | 2 => "open",
            _ => "",
        }
    } else if flag(el, UIA_SelectionItemIsSelectedPropertyId) {
        "selected"
    } else {
        ""
    };
    let r = el.CachedBoundingRectangle().unwrap_or_default();
    let enabled = el.CachedIsEnabled().unwrap_or_default().as_bool();
    let works = enabled
        && (writes
            || !matches!(kind, "text" | "image" | "group")
            || flag(el, UIA_IsInvokePatternAvailablePropertyId)
            || flag(el, UIA_IsScrollPatternAvailablePropertyId));
    Item {
        kind: kind.into(),
        name,
        value,
        state: state.into(),
        password,
        enabled,
        works,
        writes,
        focused: el.CachedHasKeyboardFocus().unwrap_or_default().as_bool(),
        at: (
            r.left,
            r.top,
            r.right.saturating_sub(r.left),
            r.bottom.saturating_sub(r.top),
        ),
        depth,
        ..Default::default()
    }
}
unsafe fn value(el: &IUIAutomationElement) -> Res<String> {
    if el.CurrentIsPassword().map_err(err)?.as_bool() {
        return Ok(String::new());
    }
    el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        .and_then(|p| p.CurrentValue())
        .or_else(|_| {
            el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?
                .DocumentRange()?
                .GetText(-1)
        })
        .or_else(|_| {
            el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )?
            .CurrentValue()
        })
        .map(|v| String::from_utf16_lossy(&v))
        .map_err(|_| "Cannot read that field.".into())
}
impl Automation {
    pub(super) fn read(&mut self, id: u64, save: bool) -> Res<Look> {
        let (h, win) = checked_window(id)?;
        if save {
            self.trees.remove(&id);
        }
        responsive(h)?;
        let start = Instant::now();
        self.trees.retain(|&w, _| pid(hwnd(w)) != 0);
        let ui = self.automation()?;
        // Reuse only request definitions. Every read still fetches fresh controls.
        let explorer = win.exe == "explorer.exe";
        let request = &mut self.requests[explorer as usize];
        if request.is_none() {
            *request = Some(unsafe { cache(&ui, explorer).map_err(err)? });
        }
        let c = request.as_ref().unwrap();
        let chrome = class(h).starts_with("Chrome_WidgetWin");
        for attempt in 0..3 {
            let mut look = Look {
                win: win.clone(),
                ..Default::default()
            };
            let mut elements = HashMap::new();
            let mut roots = vec![h];
            roots.extend(handles(None).into_iter().filter(|&o| unsafe {
                o != h && GetAncestor(o, GA_ROOTOWNER) == h && pid(o) == pid(h)
            }));
            for root in roots {
                if look.items.len() >= 400 || start.elapsed() > Duration::from_millis(2350) {
                    look.cut = true;
                    break;
                }
                // Explorer can replace its view while a folder is opening.
                let mut top = unsafe { ui.ElementFromHandleBuildCache(root, c) };
                for _ in 0..2 {
                    if !top
                        .as_ref()
                        .is_err_and(|e| e.code().0 as u32 == UIA_E_ELEMENTNOTAVAILABLE)
                        || start.elapsed() >= Duration::from_millis(1600)
                        || pid(root) == 0
                    {
                        break;
                    }
                    wait(90);
                    top = unsafe { ui.ElementFromHandleBuildCache(root, c) };
                }
                let top = match top {
                    Ok(v) => v,
                    Err(_) if root != h => {
                        look.cut = true;
                        continue;
                    }
                    Err(e) => return Err(err(e)),
                };
                // Keep one cursor per ancestor. Don't fetch thousands of siblings
                // that the item or time limit will discard.
                enum Visit {
                    Root(IUIAutomationElement),
                    Children(IUIAutomationElementArray, std::ops::Range<i32>),
                }
                let mut todo = vec![(Visit::Root(top), 0u16)];
                let mut visited = 0;
                while let Some((visit, depth)) = todo.pop() {
                    visited += 1;
                    if look.items.len() >= 400
                        || start.elapsed() > Duration::from_millis(2350)
                        || visited > 2000
                        || depth > 100
                    {
                        look.cut = true;
                        break;
                    }
                    unsafe {
                        let el = match visit {
                            Visit::Root(el) => el,
                            Visit::Children(children, mut indices) => {
                                let child = children.GetElement(indices.next().unwrap());
                                if !indices.is_empty() {
                                    todo.push((Visit::Children(children, indices), depth));
                                }
                                let Ok(child) = child else {
                                    look.cut = true;
                                    continue;
                                };
                                child
                            }
                        };
                        if depth > 0 && el.CachedIsOffscreen().is_ok_and(|v| v.as_bool()) {
                            continue;
                        }
                        let mut item = describe_item(&el, depth);
                        if item.password
                            || item.works
                            || !item.name.is_empty()
                            || !item.value.is_empty()
                        {
                            self.next = self.next.wrapping_add(1);
                            item.id = self.next;
                            if matches!(
                                win.exe.as_str(),
                                "chrome.exe" | "msedge.exe" | "firefox.exe" | "brave.exe"
                            ) && item.kind == "field"
                                && item.name.to_lowercase().contains("address")
                                && !item.value.is_empty()
                            {
                                look.url = Some(item.value.clone())
                            }
                            look.items.push(item);
                            if save {
                                elements.insert(self.next, el.clone());
                            }
                        }
                        if let Ok(children) = el.GetCachedChildren() {
                            let n = children.Length().map_err(err)?;
                            if n > 2000 {
                                look.cut = true
                            }
                            if n > 0 {
                                todo.push((Visit::Children(children, 0..n.min(2000)), depth + 1));
                            }
                        }
                    }
                }
            }
            if !look.cut
                && chrome
                && attempt < 2
                && !look.items.iter().any(|i| i.kind == "document")
            {
                wait(160);
                continue;
            }
            if save {
                self.trees.insert(id, elements);
            }
            return Ok(look);
        }
        Err("Cannot read that window.".into())
    }
    pub(super) fn activate(&self, id: u64, item: u32, how: Press) -> Res<bool> {
        let el = self.element(id, item)?;
        unsafe {
            if how == Press::Once {
                if let Ok(t) =
                    el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                {
                    return t.Toggle().map(|_| false).map_err(err);
                }
                if let Ok(t) =
                    el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                {
                    return t.Invoke().map(|_| false).map_err(err);
                }
                if let Ok(t) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                ) {
                    return t.Select().map(|_| false).map_err(err);
                }
                if let Ok(t) = el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                    UIA_ExpandCollapsePatternId,
                ) {
                    return if t.CurrentExpandCollapseState().map_err(err)?
                        == ExpandCollapseState_Expanded
                    {
                        t.Collapse()
                    } else {
                        t.Expand()
                    }
                    .map(|_| false)
                    .map_err(err);
                }
                if let Ok(t) = el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                    UIA_LegacyIAccessiblePatternId,
                ) {
                    if t.CurrentDefaultAction().is_ok_and(|s| !s.is_empty()) {
                        return t.DoDefaultAction().map(|_| false).map_err(err);
                    }
                }
            }
            let r = el.CurrentBoundingRectangle().map_err(err)?;
            if r.right <= r.left || r.bottom <= r.top {
                return Err("That control is not visible.".into());
            }
            input::click(id, r.left.midpoint(r.right), r.top.midpoint(r.bottom), how)
        }
    }
    pub(super) fn fill(&self, id: u64, item: u32, text: &str, replace: bool) -> Res<String> {
        let el = self.element(id, item)?;
        unsafe {
            let secret = el.CurrentIsPassword().map_err(err)?.as_bool();
            if replace || !secret {
                let mut content = if replace { String::new() } else { value(&el)? };
                content.push_str(text);
                if let Ok(v) =
                    el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                {
                    if v.CurrentIsReadOnly().map_err(err)?.as_bool() {
                        return Err("That field is read only.".into());
                    }
                    input::go()?;
                    v.SetValue(&BSTR::from(content.as_str()))
                        .map_err(|_| "Cannot write to that field.")?;
                    return if secret {
                        Ok(String::new())
                    } else {
                        value(&el)
                    };
                }
                if let Ok(v) = el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                    UIA_LegacyIAccessiblePatternId,
                ) {
                    input::go()?;
                    if v.SetValue(&HSTRING::from(content)).is_ok() {
                        return if secret {
                            Ok(String::new())
                        } else {
                            value(&el)
                        };
                    }
                }
            }
            let h = check(id)?;
            input::bring(h)?;
            el.SetFocus().map_err(err)?;
            if !el.CurrentHasKeyboardFocus().map_err(err)?.as_bool() {
                return Err("That field did not get focus.".into());
            }
            input::keys(Some(h), if replace { "ctrl+a" } else { "ctrl+end" })?;
            if text.is_empty() && replace {
                input::keys(Some(h), "backspace")?
            } else {
                input::type_text(h, text)?
            }
            wait(60);
            if secret {
                Ok(String::new())
            } else {
                value(&el)
            }
        }
    }
    pub(super) fn move_page(&self, id: u64, item: Option<u32>, way: Way, pages: u32) -> Res<()> {
        let h = check(id)?;
        let el = match item {
            Some(i) => Some(self.element(id, i)?),
            None => self.trees.get(&id).and_then(|t| {
                t.iter()
                    .filter(|(_, e)| unsafe { flag(e, UIA_IsScrollPatternAvailablePropertyId) })
                    .min_by_key(|(i, _)| *i)
                    .map(|(_, e)| e.clone())
            }),
        };
        unsafe {
            if let Some(p) = el.as_ref().and_then(|e| {
                e.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
                    .ok()
            }) {
                let no = ScrollAmount_NoAmount;
                let up = ScrollAmount_LargeDecrement;
                let down = ScrollAmount_LargeIncrement;
                let (x, y) = match way {
                    Way::Top | Way::Bottom => {
                        return p
                            .SetScrollPercent(-1., if way == Way::Top { 0. } else { 100. })
                            .map_err(err)
                    }
                    Way::Left => (up, no),
                    Way::Right => (down, no),
                    Way::Up => (no, up),
                    Way::Down => (no, down),
                };
                for _ in 0..pages {
                    input::go()?;
                    p.Scroll(x, y).map_err(err)?
                }
                return Ok(());
            }
            input::bring(h)?;
            if let Some(e) = el {
                e.SetFocus().map_err(err)?
            }
            let key = match way {
                Way::Top => "ctrl+home",
                Way::Bottom => "ctrl+end",
                Way::Up => "pageup",
                Way::Down => "pagedown",
                Way::Left => "left",
                Way::Right => "right",
            };
            for _ in 0..pages {
                input::keys(Some(h), key)?
            }
            Ok(())
        }
    }
}
