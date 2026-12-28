(()=>{if(window.__ronin)return;let shown=[],n=0,last=performance.now();const born=Math.random(),seen=new WeakSet(),see=new MutationObserver(l=>{n+=l.length;last=performance.now()}),
watch=r=>{if(!seen.has(r)){seen.add(r);see.observe(r,{subtree:true,childList:true,attributes:true,characterData:true})}};watch(document);
const all=()=>{const out=[],go=r=>{for(const e of r.querySelectorAll('*')){out.push(e);if(e.shadowRoot){watch(e.shadowRoot);go(e.shadowRoot)}}};go(document);return out};
const sel='a[href],button,input:not([type=hidden]),select,textarea,summary,[role=button],[role=link],[role=tab],[role=checkbox],[role=radio],[role=switch],[role=menuitem],[role=option],[role=combobox],[role=slider],[contenteditable=""],[contenteditable=true],[onclick]';
const tidy=s=>(s||'').replace(/\s+/g,' ').trim(),txt=e=>e.matches('textarea,[contenteditable=""],[contenteditable=true]')||e.tagName==='INPUT'&&!/^(button|submit|reset|checkbox|radio|file|image|range|color)$/.test(e.type);
const vis=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&e.checkVisibility({visibilityProperty:true,opacityProperty:false})};
const box=e=>vis(e)?e:(e.labels&&[...e.labels].find(vis))||null;
const items=()=>{const l=[];for(const e of all()){let k=e.matches(sel);
  if(!k&&e.children.length<6&&getComputedStyle(e).cursor==='pointer'&&!e.closest('a,button,label,summary,[role]')&&!(e.parentElement&&getComputedStyle(e.parentElement).cursor==='pointer')&&tidy(e.innerText).length<90)k=true;
  if(k&&box(e))l.push(e)}return l};
const name=e=>{const by=e.getAttribute('aria-labelledby');return tidy(e.getAttribute('aria-label')||(by&&by.split(/\s+/).map(i=>{const x=e.getRootNode().getElementById(i);return x?x.innerText:''}).join(' '))
  ||(e.labels&&e.labels.length&&[...e.labels].map(l=>{const c=l.cloneNode(true);c.querySelectorAll('select,textarea,input,button').forEach(x=>x.remove());return c.textContent}).join(' '))||(/^(submit|button|reset)$/.test(e.type)&&e.tagName==='INPUT'&&e.value)||(!txt(e)&&e.tagName!=='SELECT'&&e.innerText)
  ||e.placeholder||e.title||(e.querySelector&&e.querySelector('img[alt],svg title')&&(e.querySelector('img[alt]')||{}).alt||tidy(e.querySelector&&e.querySelector('svg title')?e.querySelector('svg title').textContent:''))||e.name||e.id||'').slice(0,90)};
const kind=e=>{const r=e.getAttribute('role');if(r)return r;if(txt(e))return e.type&&!/^(text|textarea)$/.test(e.type)?e.type+' box':'text box';if(e.tagName==='A')return'link';if(e.tagName==='SELECT')return'list';if(/^(checkbox|radio|range|file|color)$/.test(e.type))return e.type;if(e.tagName==='BUTTON'||e.tagName==='INPUT'||e.tagName==='SUMMARY')return'button';return'clickable'};
const off=e=>e.matches(':disabled')||e.getAttribute('aria-disabled')==='true';
const state=e=>{let s='';if(txt(e)){const v=e.value!==undefined?e.value:e.innerText;s=e.type==='password'?(v?' = (filled in)':' (empty)'):v?' = "'+tidy(v).slice(0,80)+'"':' (empty)'}
  else if(e.tagName==='SELECT')s=' = "'+tidy(e.selectedOptions[0]&&e.selectedOptions[0].text)+'", choices: '+[...e.options].slice(0,12).map(o=>tidy(o.text)).join(' / ')+(e.options.length>12?' / …':'');
  else if(/^(checkbox|radio)$/.test(e.type))s=e.checked?' (on)':' (off)';else if(e.type==='range')s=' = '+e.value;else for(const k of['checked','selected','expanded','pressed']){const v=e.getAttribute('aria-'+k);if(v)s+=' ('+k+': '+v+')'}
  return s+(off(e)?' (disabled)':'')};
const tag=e=>e.tagName.toLowerCase()+(e.id?'#'+e.id:'')+(typeof e.className==='string'&&e.className.trim()?'.'+e.className.trim().split(/\s+/).slice(0,2).join('.'):'');
const deep=(x,y)=>{let e=document.elementFromPoint(x,y);while(e&&e.shadowRoot){const i=e.shadowRoot.elementFromPoint(x,y);if(!i||i===e)break;e=i}return e};
const up=(e,p)=>{for(;e;e=e.parentNode||e.host)if(e===p)return true;return false};
const focused=()=>{let e=document.activeElement;while(e&&e.shadowRoot&&e.shadowRoot.activeElement)e=e.shadowRoot.activeElement;return e};
const fire=(e,t,C,o)=>e.dispatchEvent(new C(t,Object.assign({bubbles:true,cancelable:true,composed:true,view:window},o)));
const change=e=>{fire(e,'input',Event,{});fire(e,'change',Event,{})};
// a box says it was changed when the user leaves it
let typed=null;const leave=to=>{const a=focused();if(typed&&typed.e!==to){const t=typed;typed=null;if(t.e.isConnected&&!t.told)fire(t.e,'change',Event,{})}if(a&&a!==document.body&&a!==to&&!up(to,a))a.blur()};
const find=(num,nm,want,what)=>{if(num){const e=shown[num-1];return e?e.isConnected?[e]:'Number '+num+' is no longer on the page.':'There is no number '+num+' in the last list.'}
  if(!nm)return'Give a name or a number.';const q=tidy(nm).toLowerCase(),l=items().filter(want||(()=>true)),t=l.map(e=>[e,name(e).toLowerCase().replace(/[*:]+$/,'').trim()]);const qq=q.replace(/[*:]+$/,'').trim();
  let r=t.filter(x=>x[1]===qq);if(!r.length)r=t.filter(x=>x[1].startsWith(qq));if(!r.length)r=t.filter(x=>x[1].includes(qq));
  if(!r.length){const m=all().filter(e=>!e.children.length&&tidy(e.innerText).toLowerCase()===q&&vis(e));if(m.length&&!want)return[m[0]];return'There is no '+(what==='type'?'text box':want?'list':'control')+' named "'+nm+'" on the page now.'}
  if(r.length>1&&new Set(r.map(x=>x[1])).size===1&&r[0][1]===qq)return[r[0][0],r.length];return r.length>1&&r[0][1]!==qq?'"'+nm+'" fits several: '+r.slice(0,6).map(x=>name(x[0])).join(' / ')+'. Give the full name.':[r[0][0]]};
const act=(what,num,nm,text)=>{const no=s=>({ok:false,said:s}),yes=s=>({ok:true,said:s});
  if(what==='press'){if(nm||num){const f=find(num,nm);if(typeof f==='string')return no(f);f[0].focus()}return yes('')}
  if(what==='scroll'&&!nm&&!num){const s=document.scrollingElement,h=innerHeight*.85,d=(text||'down').toLowerCase(),y=scrollY;if(d.includes('bottom')||d==='end')scrollTo(0,s.scrollHeight);else if(d==='top')scrollTo(0,0);else if(d==='left'||d==='right')scrollBy(d==='left'?-300:300,0);else scrollBy(0,d==='up'?-h:h);return yes('Scrolled '+d+', now at '+Math.round(scrollY)+' of '+Math.max(0,s.scrollHeight-innerHeight)+'.')}
  const f=find(num,nm,what==='type'?(e=>txt(e)||/^(range|color)$/.test(e.type)):what==='select'?(e=>e.tagName==='SELECT'):null,what);if(typeof f==='string')return no(f);const e=f[0],who='"'+(name(e)||tag(e))+'"',b=box(e)||e,more=f[1]>1?' ('+f[1]+' have that name; this was the first)':'';
  b.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'});if(what==='scroll')return yes('Scrolled to '+who+'.');
  if(off(e))return no(who+' is disabled, so a person can\'t use it now.');
  if(what==='select'){if(e.tagName!=='SELECT')return no(who+' is not a list; click it and then its choice.');const q=tidy(text).toLowerCase(),o=[...e.options].find(o=>tidy(o.text).toLowerCase()===q||o.value.toLowerCase()===q)||[...e.options].find(o=>tidy(o.text).toLowerCase().includes(q)&&q);if(!o)return no(who+' has no choice "'+text+'". It has: '+[...e.options].slice(0,30).map(o=>tidy(o.text)).join(' / '));leave(e);e.focus();e.value=o.value;o.selected=true;change(e);return yes('Chose "'+tidy(o.text)+'" in '+who+'.')}
  const r=b.getClientRects()[0]||b.getBoundingClientRect(),x=Math.min(innerWidth-1,Math.max(0,r.left+r.width/2)),y=Math.min(innerHeight-1,Math.max(0,r.top+r.height/2)),hit=deep(x,y);
  if(r.right<=0||r.left>=innerWidth||r.bottom<=0||r.top>=innerHeight)return no(who+' lies outside the visible page, so a person can\'t reach it.');
  if(hit&&!up(hit,b)&&!up(b,hit)&&!(hit.closest('label')&&hit.closest('label').control===e))return no(who+' is covered by '+tag(hit)+(tidy(hit.innerText)?' ("'+tidy(hit.innerText).slice(0,50)+'")':'')+', so a person can\'t click it.');
  if(what==='type'){if(!txt(e)&&!/^(range|color)$/.test(e.type))return no(who+' is not a text box.');if(e.readOnly)return no(who+' can only be read.');leave(e);e.focus();const kind=e.type||'';
    if(e.isContentEditable&&e.value===undefined){getSelection().selectAllChildren(e);document.execCommand(text?'insertText':'delete',false,text);return yes('Typed into '+who+'. It holds "'+tidy(e.innerText).slice(0,80)+'".')}
    typed={e:e,told:false};e.addEventListener('change',()=>{if(typed&&typed.e===e)typed.told=true},{once:true});
    if(/^(date|time|datetime-local|month|week|range|color)$/.test(kind)){Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,text);change(e);typed=null}
    else{e.select();const old=e.value;if(old!==text){document.execCommand(text?'insertText':'delete',false,text);
      if(e.value===old&&!(kind==='number'&&text&&isNaN(text))){Object.getOwnPropertyDescriptor(e.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype,'value').set.call(e,text);fire(e,'input',Event,{})}}}
    const v=e.value;return yes('Typed into '+who+more+'.'+(v!==text&&kind!=='password'?' It now holds "'+v.slice(0,80)+'", not what was typed.':''))}
  if(e.tagName==='SELECT')return no(who+' is a list. Use select with its choice.');
  aim={b:b,x:r.left,y:r.top,hit:false};addEventListener('click',ev=>{if(aim&&ev.composedPath().some(q=>q===b||q===e))aim.hit=true},{capture:true,once:true});
  return{ok:true,said:'Clicked '+who+more+'.',x:x,y:y}};
let aim=null;
const now=()=>{const a=focused();return a&&a!==document.body?name(a):''};
// a value set by script tells of its change only here, once the box is left
const after=()=>{if(typed&&focused()!==typed.e){const t=typed;typed=null;if(t.e.isConnected&&!t.told)fire(t.e,'change',Event,{})}
  // it moved away between the finger going down and up, so the click went past it
  const a=aim;aim=null;if(!a||a.hit||!a.b.isConnected||!vis(a.b))return false;const r=a.b.getClientRects()[0];return Math.abs(r.left-a.x)+Math.abs(r.top-a.y)>2};
const mark=()=>{const a=focused();return [JSON.stringify([born,n,location.href,scrollX,scrollY,all().filter(e=>e.matches('input,textarea,select')).map(e=>e.type==='password'?e.value.length:(e.checked?'x':'')+e.value).join('|'),]),a&&txt(a)?tag(a):'']};
const report=(small,fresh)=>{shown=items();const p=[],s=document.scrollingElement||document.documentElement,w=document.documentElement.clientWidth;
  if(s.scrollWidth>w+1){let worst=null,far=w+1;const cut=e=>{for(let q=e.parentElement;q&&q!==document.body;q=q.parentElement)if(getComputedStyle(q).overflowX!=='visible')return true;return false};
    for(const e of document.body.querySelectorAll('*')){const r=e.getBoundingClientRect().right+scrollX;if(r>far&&vis(e)&&!cut(e)){far=r;worst=e}}
    p.push('The page is wider than the '+(small?'phone screen':'window')+': it scrolls sideways to '+s.scrollWidth+' of '+w+' points'+(worst?', because of '+tag(worst)+(tidy(worst.innerText)?' ("'+tidy(worst.innerText).slice(0,40)+'")':''):'')+'.')}
  if(fresh&&small&&!document.querySelector('meta[name=viewport]'))p.push('There is no viewport tag, so real phones show the whole page tiny and zoomed out.');
  if(fresh)for(const i of document.images)if(i.complete&&!i.naturalWidth&&i.getAttribute('src')&&vis(i))p.push('A picture does not show: '+(i.alt||i.getAttribute('src')).slice(0,100));
  const l=shown.slice(0,90).map((e,i)=>(i+1)+' '+kind(e)+' "'+name(e)+'"'+state(e));if(shown.length>90)l.push('… and '+(shown.length-90)+' more');
  const t=(document.body?document.body.innerText:'').replace(/[ \t]+/g,' ').replace(/\n\s*\n+/g,'\n').trim();return{items:l,problems:p,text:t.length>5000?t.slice(0,5000)+'\n… ('+(t.length-5000)+' more characters)':t}};
// what a control holds, for a check; also a part of the page by its id
const get=nm=>{let f=find(0,nm);if(typeof f==='string'){const i=document.getElementById(nm);if(!i)return{ok:false,said:f};f=[i]}const e=f[0],a=['checked','selected','pressed','expanded'].map(k=>e.getAttribute('aria-'+k)).find(v=>v);
  return{ok:true,off:off(e),on:/^(checkbox|radio)$/.test(e.type)?String(e.checked):a||'',val:e.tagName==='SELECT'?tidy(e.selectedOptions[0]&&e.selectedOptions[0].text):e.type==='password'?(e.value?'(filled in)':''):txt(e)||e.tagName==='OUTPUT'||e.type==='range'?String(e.value!==undefined?e.value:e.innerText):tidy(e.innerText)}};
const links=()=>all().filter(e=>e.matches('a[href]')).map(e=>e.href).filter(h=>typeof h==='string');
window.__ronin={act,now,after,mark,report,get,links,quiet:()=>document.readyState==='loading'?0:performance.now()-last}})()
