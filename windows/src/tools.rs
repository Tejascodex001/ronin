//! What he can do. Every act of a brain goes through `call`: first the rules, then a question when one is due, then the act.
use serde_json::{json, Map, Value};

use crate::config::{self, Asks, Config, Mind, Strong};
use crate::desk::{Desk, Res, Shell};
use crate::guard::{self, Verdict};
use crate::outside::{self, Fine};
use crate::screen::{self, Screen};
use crate::talk::Talk;
use crate::text::{first, has, letters, Args};
use crate::web::{self, Web};
use crate::wire::Stop;
use crate::{check, commands, everyday, files, overdrive, paths, switch};
use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, Mutex};
use url::Url;

pub const NO: &str = "The user said no. Do not try again, and not in another way either: no other key, button, command or tool for the same thing. Say what you left out.";
pub const LOCKED: &str = "That may hold passwords or keys, so it is off limits.";
pub const SETTINGS: &str = "That is outside the user's own files, or a hidden or settings file, so I don't change it.";
/// name, type ("string", "integer", "boolean", "strings"), what it is, whether it is needed
pub type Need = (&'static str, &'static str, &'static str, bool);
pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub needs: &'static [Need],
    /// Also given to a small model on this computer, for which every tool costs reading time.
    pub slim: bool,
}
impl Tool {
    pub fn shape(&self) -> Value {
        let p: Map<String, Value> = self.needs.iter().map(|(n, t, a, _)| {
            let mut field = match *t {
                "strings" => json!({"type": "array", "items": {"type": "string"}}),
                "steps" => json!({"type": "array", "items": {"type": "object"}}),
                _ => json!({"type": t}),
            };
            if !a.is_empty() {
                field["description"] = json!(a);
            }
            (n.to_string(), field)
        }).collect();
        json!({"type": "object", "properties": p, "required": self.needs.iter().filter(|n| n.3).map(|n| n.0).collect::<Vec<_>>()})
    }
    pub fn openai(&self) -> Value {
        json!({"type": "function", "function": {"name": self.name, "description": self.about, "parameters": self.shape()}})
    }
    pub fn claude(&self) -> Value {
        json!({"name": self.name, "description": self.about, "input_schema": self.shape()})
    }
}

macro_rules! tools {
    ($($slim:ident $name:literal $about:tt [$($n:literal $t:literal $a:literal $must:literal),*])*) => {
        &[$(Tool { name: $name, about: $about, needs: &[$(($n, $t, $a, $must)),*], slim: slim!($slim) }),*]
    };
}
macro_rules! slim {
    (small) => { true };
    (big) => { false };
}
/// The order stays the same for good, so that a brain can keep having read it.
pub const ALL: &[Tool] = tools! {
    small "look_at_screen" "Read a window: its text and numbered controls. Works for windows behind others too. Needed before you click or type." ["app" "string" "Program or window title. Empty for the one in front" false, "find" "string" "Only show what matches these words" false, "picture" "boolean" "Also get a picture, when how it looks matters. A window that names little brings it by itself" false]
    small "open_app" "Start a program or bring it to the front, and read its window." ["name" "string" "Its name in the Start menu" true]
    small "quit_app" "Close a program. It asks the user itself about unsaved work." ["name" "string" "The program" true]
    big "open_apps" "List the open windows." []
    small "click" "Press a numbered control of the window you looked at last." ["item" "integer" "Its number" false, "what" "string" "Only for something that has no number, such as an icon or a spot in a drawing, video or map: its name or what it looks like, like \"the brush tool in the bar on the left\". You need not see or recognise it yourself: it is found from these words" false, "how" "string" "once, double or right" false, "x" "integer" "Across, in the last picture. Only when it has no number" false, "y" "integer" "Down, in the last picture" false]
    small "type_text" "Write into a field of that window, in place of what stands there." ["text" "string" "What to write" true, "item" "integer" "The field's number. Without it: where the cursor is" false, "add" "boolean" "Behind what stands there" false, "enter" "boolean" "Press Enter afterwards" false]
    small "press_key" "Press keys in that window, such as enter, ctrl+s, alt+left." ["keys" "string" "The keys" true]
    big "scroll" "Scroll that window and read it again." ["way" "string" "down, up, left, right, top or bottom" false, "to" "string" "Instead: words of a heading or text to bring into view, also when it is far out of sight" false, "pages" "integer" "How far, 1 if left out" false, "item" "integer" "Only scroll the list with this number" false]
    big "drag" "Drag something in the window you last looked at: a slider, a file, a clip, a corner. The spot you grab is what lands on the target: for something that has to start somewhere, grab it just inside its left end, not in its middle." ["from" "integer" "Number of what to drag" false, "to" "integer" "Number of where to drop it" false, "from_what" "string" "Or what to drag has no number: its name or looks, like \"just inside the left end of the clip Intro\"" false, "to_what" "string" "Where to drop it, in words, when that has no number" false, "along" "string" "across to move it only sideways, as on a timeline or slider; down to move it only up or down" false, "from_x" "integer" "Or the spot in the last picture" false, "from_y" "integer" "Down, in the last picture" false, "to_x" "integer" "Where to drop it, in the last picture" false, "to_y" "integer" "Down, in the last picture" false]
    big "point_out" "Circle things on the user's screen with a short label, when they ask where something is or how to do it themselves. Look at the window first." ["marks" "steps" "Each one {item or what, label}: its number in the last look, or when it has none its name or looks, like \"the eyedropper\"; and two to five words" true]
    big "do_steps" "Do several things in that window at once. Much faster than one by one, so use it whenever the numbers are known." ["steps" "steps" "Each one of {do:click, item or what} {do:type,item,text,enter} {do:key,keys} {do:scroll,way or to} {do:wait,seconds}" true]
    big "wait_for_user" "Hand the window to the user for what only they may do: a password or sign-in, a code, a payment, an \"I'm not a robot\" check. Comes back when they are done." ["what" "string" "What they should do, one sentence" true]
    small "open_url" "Open a page in the user's browser, for them to see." ["url" "string" "Full link" true, "browser" "string" "Only when they named one, such as firefox" false, "behind" "boolean" "true when they want it in the background and keep seeing what they see now" false]
    small "open_search" "Open a search in the user's browser, when they want to see the results themselves." ["query" "string" "Search words, without the site's name" true, "site" "string" "The site to search on, if they named one" false]
    small "web_search" "Search the web yourself. Gives titles, links and short texts." ["query" "string" "Search words" true]
    small "read_page" "Read a public web page yourself, or a PDF or Office file on the web." ["url" "string" "Full link" true, "from" "integer" "Read on from here" false]
    small "list_folder" "List what is in a folder." ["path" "string" "The folder" true, "kind" "string" "Only this ending, such as pdf" false]
    small "find_files" "Find files and folders by name." ["name" "string" "Words of the name" true, "folder" "string" "Where; the user's own folder if left out" false]
    big "search_files" "Find text inside files, also in Word, Excel and PDF files. Gives files, line numbers and lines." ["text" "string" "The text" true, "folder" "string" "Where" true, "kind" "string" "Only this ending, such as py" false]
    small "read_file" "Read a file, with line numbers. In a picture it reads the words." ["path" "string" "The file" true, "from" "integer" "First line" false, "to" "integer" "Last line" false]
    small "write_file" "Write a text file. The old one goes to the Recycle Bin." ["path" "string" "The file" true, "text" "string" "All of its text" true, "add" "boolean" "Add to its end instead" false]
    big "edit_file" "Change a part of a text file." ["path" "string" "The file" true, "old" "string" "The text as it stands there, exact, and enough of it to be the only place" true, "new" "string" "What to put there" true, "all" "boolean" "Every place" false]
    big "move_file" "Move or rename a file or folder." ["from" "string" "What" true, "to" "string" "The new path" true]
    big "trash_file" "Put a file or folder into the Recycle Bin." ["path" "string" "What" true]
    big "make_folder" "Make a folder." ["path" "string" "The folder" true]
    big "open_file" "Open a file or folder on the screen, for the user to see." ["path" "string" "What" true]
    big "terminal_command" "Run one command in a terminal window the user has open (Windows Terminal, PowerShell, WSL, Termius and others), so they see it there. Use this, and not run_command, whenever they speak of the terminal by name or point at it: 'list the folders in PowerShell', 'run it there'. It types the command, checks that it arrived and presses Enter; simple looking commands run at once, others are shown to the user first by the app. Answers with what the terminal shows then. Never type into a terminal in any other way." ["command" "string" "The command, one line. Leave out with stop" false, "app" "string" "The terminal's name. Leave out for the one in front" false, "stop" "boolean" "true to press ctrl+c there and end what is running" false]
    big "run_command" "Run a PowerShell command and get its output. For work on files, projects and programs that no other tool does. Only ones that just look run at once; for the others the user is asked, so put a job into few commands." ["command" "string" "The command" true, "folder" "string" "Where to run it" false, "seconds" "integer" "How long it may take, 60 if left out, at most 1800" false]
    big "read_clipboard" "Read the text on the clipboard." []
    big "set_clipboard" "Put text on the clipboard." ["text" "string" "The text" true]
    small "set_timer" "Start a countdown. The user is told when it ends. For a time of day or another day use add_reminder." ["minutes" "number" "How long" true, "label" "string" "What it is for" false]
    small "set_volume" "Set the sound." ["percent" "integer" "0 to 100" false, "mute" "boolean" "Off or on again" false]
    small "media" "The play, pause and skip keys, for what is loaded already." ["action" "string" "play, pause, next or previous" true]
    big "draft_email" "Open a filled-in draft in the user's mail program. Never sends it. The mail is from the user, so never sign it as Ronin." ["to" "string" "Addresses, empty if not known" false, "subject" "string" "Subject" true, "body" "string" "The mail" true]
    small "take_note" "Add a line to the user's notes file." ["text" "string" "The note" true]
    big "remember" "Remember a lasting fact about the user that they told you." ["fact" "string" "One short sentence" true]
    big "pc_status" "Battery, free disk space and memory." []
    big "set_brightness" "How bright the screen is. Without a number it tells." ["percent" "integer" "0 to 100" false]
    big "open_settings" "Open a page of the Windows settings, for the user to see." ["page" "string" "Such as wifi, bluetooth, display, sound, default apps, windows update" true]
    big "arrange_window" "Move a window on the screen." ["name" "string" "Its program or title, empty for the one in front" false, "where" "string" "left, right, top, bottom, maximise, minimise, restore or next_screen" true]
    big "side_job" "Start another job that runs at the same time as this one, with a brain of its own. For a request that holds jobs which don't need each other. Returns at once. The user hears its result by itself, so don't wait for it." ["title" "string" "Two to five words, such as: New models on Hugging Face" true, "job" "string" "The whole job in the user's words, with everything it needs from this talk: names, links, what they want to get" true]
    big "schedule" "Do a job later, repeat it, or watch a web page for changes. Not for a plain reminder or timer." ["task" "string" "The whole job, clear without this talk" true, "at" "string" "Once: YYYY-MM-DD HH:MM. Repeating: HH:MM, with days" false, "days" "string" "every day, weekdays, or such as mon,thu" false, "every" "integer" "Or minutes between runs, 15 or more" false, "url" "string" "Page to watch: the job runs only when it changed" false]
    big "schedules" "List the scheduled jobs, or pause, resume or delete one." ["action" "string" "list, pause, resume or delete" true, "number" "integer" "Its number in the list" false]
    big "find_duplicates" "Find files that are in a folder more than once, compared by what is in them." ["path" "string" "The folder" true]
    big "notes_todo" "List the open to-dos in the user's Markdown or Obsidian notes, with numbers for notes_done, and the notes' own rules. One call is enough for what they have to do." ["folder" "string" "Full path of the notes. Leave out for the open Obsidian vault" false, "words" "string" "Only to-dos with all these words, such as a person or a project" false]
    big "notes_done" "Tick off to-dos and add lines in those notes, all in one call. It asks the user itself." ["done" "steps" "Each one {number, text, note}: its number from notes_todo, its first words copied from there, and how it was solved if somebody said so" false, "add" "steps" "Each one {file, under, text}: the note as notes_todo writes it, the heading or line it goes under or nothing for the end, and the line as it should stand there" false, "folder" "string" "Full path of the notes, if notes_todo was given one" false]
    big "write_sheet" "Make an Excel file, or change one. Looks, formulas and other sheets stay as they are. Always use this for them, not clicks and no program. Totals as formulas, such as =SUM(B2:B6)." ["path" "string" "Ends in .xlsx" true, "rows" "string" "A table: one row per line, commas between the cells, the headings first" false, "at" "string" "Its first cell, normally A1. For a file that is there: end to add below the others, or a cell" false, "cells" "steps" "Single cells: {cell:C5, value:a number, a text or =formula}" false, "sheet" "string" "Name of the sheet, the first one if left out" false, "new_sheet" "boolean" "Add it as a new sheet to a file that is there" false, "chart" "object" "Only in a new file: {type:bar, line or pie, title, labels:A2:A6, values:B2:B6}" false]
    big "write_document" "Make a Word file or a PDF: a letter, an invoice, a report. Or replace words in a Word file that is there; its looks stay. Always use this for them, not clicks and no program. Work out sums first. What the user must still fill in stands in [square brackets]." ["path" "string" "Ends in .docx or .pdf" true, "text" "string" "The whole document. # Title, ## Heading, - point, 1. numbered, **bold**, --- a line across, >> at the right, such as a date, | Item | Amount | a table row, the first is the head, === a new page. An empty line makes a gap" false, "changes" "steps" "Each one {old, new}: words as they stand inside one line, and what stands there instead" false]
    big "write_slides" "Make a PowerPoint file, the whole deck in one call. Gather the facts first, then little per slide: a title that says the point and at most five short lines." ["path" "string" "Ends in .pptx" true, "slides" "steps" "In their order, the first is the title slide. Each one {title, text:one point per line, notes} and what it needs of {picture:a file, or two to four words for a free one from the web, chart:name: number per line, table:rows with | between the cells, number:one big number, label, quote, author, left_title, left, right_title, right}" true, "look" "string" "dark or light" false, "colour" "string" "Such as #4FB3BF" false]
    big "read_document" "Read a PDF, Word, Excel, PowerPoint, OpenDocument or RTF file, a scan or a picture, or find words in it. Excel comes with the cell before each value." ["path" "string" "The file" true, "find" "string" "Only the pages, slides, rows or lines with these words" false, "from" "integer" "Page, slide, row or line to begin at" false, "sheet" "string" "Only this sheet" false]
    big "local_server" "Start a server on this PC to try out a website or app, such as npm run dev or python -m http.server 8000. It keeps running while you go on, and answers with its address. Only this PC can reach it." ["action" "string" "start, log (what it printed) or stop" true, "command" "string" "The command, for start" false, "folder" "string" "Full path of the project's folder, for start" false, "port" "integer" "The port, when it matters or when several run" false, "network" "boolean" "true only when the user wants to open it on another device, such as their phone" false]
    big "watch_video" "Look into video or sound files before editing them, or check one you made: length, size, sound, what is said and when, pauses, where the picture cuts, and pictures from all through it. Give all files of a job at once." ["paths" "string" "Full paths, separated by |" true, "from" "number" "Only from this second on" false, "to" "number" "Only up to this second" false]
    big "edit_video" (crate::film::ABOUT) ["save" "string" "Full path of the new video, ending in .mp4. A new name, beside the original unless the user says otherwise" true, "clips" "steps" "The pieces in their order. One file can be used many times with other times. Each {file: full path of a video or picture, from: start in that file in seconds, to: end in that file in seconds, for a picture how many seconds it stays, speed: 2 is twice as fast, 0.5 half, volume: 0 is silent, 1 as it is, 2 twice}" true, "tidy" "string" "pauses: cut out silence between words. speech: also um, uh and words said twice" false, "shape" "string" "Such as 9:16 for phones, 1:1, 16:9. Leave out to keep it" false, "fit" "string" "When the shape is another one: crop (fills it, the default for video), blur (all of the picture on a blurred background, the default for photos and where upright and wide clips come together) or bars" false, "texts" "steps" "Words on the picture. Each {text, from and to: seconds in the NEW video, where: top, middle or bottom, big: true for a title}" false, "captions" "boolean" "true writes what is said on the picture, and into an .srt file beside it" false, "music" "string" "Full path of music to put under it" false, "music_volume" "number" "0 to 1, normally 0.15 under speech" false, "drift" "boolean" "true lets still pictures move closer slowly, for slideshows" false, "even_sound" "boolean" "true brings quiet speech up to a good loudness" false, "dissolve" "number" "Seconds in which one clip melts into the next, such as 0.5" false, "fade" "boolean" "true fades in from black at the start and out at the end" false, "brightness" "number" "-1 to 1, 0 as it is; 0.1 is a clear change" false, "contrast" "number" "1 as it is" false, "colour" "number" "Strength of the colours: 1 as it is, 0 black and white" false, "warmth" "number" "-1 cold to 1 warm" false]
    big "record_screen" "Start or stop a video recording of the whole screen. It says where it is saved. Never use the Snipping Tool for it. One the user began in another program has to be ended there." ["action" "string" "start or stop" true, "sound" "boolean" "true to record the microphone as well" false]
    big "blender" (crate::blender::ABOUT) ["code" "string" "Python for the open scene. Leave out to only look" false, "open" "string" "Full path of a .blend file to open first" false, "render" "string" "look for a private preview, or full .png or .mp4 path" false, "full" "boolean" "Film in full size" false, "export" "string" "Full .glb, .stl, .obj, .ply, .fbx, .usd or .usdz path" false, "save" "string" "Full .blend path, only when the user wants it kept" false]
    big "test_app" "Try out a phone app like a person does, on an Android emulator without a window. Build the app first. Also try turning the phone, leaving the app, and wrong input." ["app" "string" "Installed app name, package, full .apk path or built project. Leave out to go on" false, "device" "string" "Emulator or real phone, only when the user names one" false, "steps" "steps" "Up to 25 steps like test_page with do, name or number, text, keys, direction, seconds. Also rotate or home to leave and come back" false, "picture" "boolean" "true to also see it" false]
    big "test_page" "Try out a web page like a person does, in your own hidden browser without the user's sign-ins: a page from local_server, a page file, or a public site. You get its controls, its text, what each step did, and every error it reported. The page stays open for the next call, so go on without url. Test both sizes, use every control, and check that results are right, not only that something happened." ["url" "string" "Address or full path of the page, to open it. Leave out to go on with the open page" false, "size" "string" "desktop or phone" false, "steps" "steps" "What to do in order. Each one of {do:click,name} {do:type,name,text} {do:select,name,text} {do:press,keys,name} {do:scroll,direction} {do:wait,seconds,text} {do:back}; number, from the last list, can stand for name" false, "picture" "boolean" "true to also see it, to judge how it looks" false]
    big "test_site" "Test a whole website or web app fast. With only url it walks through all pages at computer and phone size, and answers with their controls and all that is broken. With plan it runs all your checks by itself, each in a fresh browser, and answers which are wrong and what the page showed then. So for any test bigger than a few clicks: first url alone, then ONE plan with every check you can think of (each function, wrong and empty input, limits, phone size), then test_page only to look closer at what went wrong." ["url" "string" "Address or full path of the front page" true, "plan" "string" "Plain lines, for example:\n# Sign up works (both)\nopen /signup\ntype Email = a@b.co\nchoose Country = India\nclick Sign up\nsee Welcome\nnot see Error\nA new # line starts the next check; (phone) or (both) sets the size. Other lines: press enter, value Total = 12 (or on, off, disabled, empty), count Apple = 2, at /home, wait 2, back, reload. Lines under \"# before each\" come first in every check, such as signing in. Names are those of the controls; every check ends with what must be seen." false]
    big "switch_brain" "Change which AI model answers the user in Ronin, when they ask for that: \"use Claude 2\", \"go back to DeepSeek\". This is about you, not about a setting in another app. Never look for files or windows to do it." ["name" "string" "Such as Claude 2 or DeepSeek" true, "always" "boolean" "true when they want it as the default, also tomorrow" false]
    big "stronger_brain" "Pass this job to a stronger AI model of the user's, which has the same tools and goes on from here. Call it at once, before you begin, for: code, real programming, to find or fix a bug in a program or project, build or change a feature, or review or speed up code; long, work over all or many of something, such as every mail, file, row or page, a full report, table or slide deck from several sources, or a plan with many conditions; assume there are dozens of things, don't go and count them first. And later for: stuck, when several really different ways failed, before you tell the user that you couldn't. Not for a question, a command, opening, playing or finding something, one form, a short text, a small script, a change of one line, reading or explaining code, or testing a site or app: those are yours, also when they take a few steps. The app asks the user when it has to." ["kind" "string" "code, long or stuck" true, "found" "string" "What you already know that helps, in a few words" false]
    big "teach_word" "Teach how a name or term is spelled, when the user says you keep mishearing or misspelling it." ["write" "string" "The right spelling" true, "heard" "string" "How it was misheard, separated by commas" false]
    big "programs" "Find, install, update or remove programs on this PC with winget. Always use this for them, not a website and no command. find first, then install with the Id it gives; take the maker's own one, not a look-alike. It asks the user itself." ["action" "string" "find, install, updates (list what is out of date), update or remove" true, "name" "string" "Words for find, else the exact Id such as VideoLAN.VLC; all for every update" false]
    big "ask_user" "Let the user pick from a list, when several things fit and only they can say which one they mean, such as two people with the same name. Not to ask whether you may, and not when you can find out yourself." ["question" "string" "One short question" true, "options" "steps" "Each one {title, note}: its name, and what tells it from the others" true]
    big "start_research" "Begin deep research on a topic or question. Returns the steps to follow." ["question" "string" "What to find out" true, "parts" "string" "The 3 to 7 smaller questions that together answer it fully, separated by |. Think of what the user would ask next: how it works, numbers, costs, dates, choices, problems, what experts disagree on" true]
    big "gather" "Run several web searches at once and read the best pages and PDFs at the same time. Returns what they say. Much faster than web_search and read_page one by one." ["searches" "string" "3 to 6 different, specific searches, separated by |" true]
    big "save_report" "Save a research report and open it for the user." ["title" "string" "Short title" true, "markdown" "string" "The report in Markdown, or its next piece" true, "more" "boolean" "true when more pieces of this report follow. Leave out on the last one" false]
    big "code_task" "Hand a coding job to an agent in T3 Code. The user picks the project and thread. Returns once sent, not when done." ["task" "string" "The whole job" true, "project" "string" "Likely project" false, "who" "string" "Only if the user named an agent" false]
    big "agents" "Coding agents. list shows who waits, runs or failed. week counts work by project. worked gives threads and commits. read shows messages, commands and errors. reply asks the user first." ["action" "string" "list, week, worked, read or reply" true, "which" "string" "Number in the last list, name or project. For read, leave out for the jobs you handed over last" false, "text" "string" "For reply: the exact text" false, "days" "integer" "For worked: how many days back" false]
    big "recent_work" "What the user worked on in the last days, in one go: what they asked in T3 Code, the files they had open, and the commits under their own name in all their projects. For \"what did I do yesterday\", a stand-up, a weekly report, or a file they had open lately and can't find." ["days" "integer" "How many days back, 1 to 31, today included. 2 when they say nothing" false]
    big "browser_page" "Read the web page in front in the user's browser as they see it, signed in, all of it with its links, also what is scrolled out of sight: a mail list, search results, a repository. This is the quick and exact way to see any web page they have open, so call it before look_at_screen; that one is for clicking and typing in the page." []
    big "video_player" "Go to a time in the YouTube video in the user's browser, or set its speed or subtitles, in one go. It tells what the player shows afterwards." ["to" "string" "The time to go to, such as 2:00 or 1:05:30. With + or - it counts from where the video is now: +30 is thirty seconds on, -10 is ten back" false, "speed" "number" "0.25 to 2, 1 is normal" false, "subtitles" "string" "on, off or a language, such as Hindi. Also when the page says they are unavailable: that is often wrong, and this looks in the player's menu" false]
    big "tabs" "The tabs of the user's browser, and of Explorer, Notepad and Terminal windows: list them, go to one, or close some. Always use this for tabs, not keys or clicks. It asks the user itself before it closes one." ["action" "string" "list, go or close" true, "which" "string" "For go and close: words of its name, its number in the list, or this" false, "all" "boolean" "For close: all that fit, when the user wants that" false]
    big "calendar_events" "Read the user's calendar: each event with its number, start, end, place, guests and meeting link, and what is still free each day. Look here before you say when the user has time." ["start" "string" "First day, YYYY-MM-DD; today if left out" false, "days" "integer" "Number of days, 1 to 31" false, "find" "string" "Only events with these words, such as a name" false]
    big "add_event" "Put an event on the user's calendar. Invites nobody. Tells you when something else is at that time already." ["title" "string" "Event name" true, "start" "string" "YYYY-MM-DD HH:MM, local time. Only the day for a whole day" true, "minutes" "integer" "Length in minutes. Leave out for one hour" false, "place" "string" "Where" false, "notes" "string" "What belongs to it, such as a link" false, "repeats" "string" "daily, weekly, monthly or yearly, when it comes back" false]
    big "change_event" "Move, rename or cancel an event that is on the calendar. Call calendar_events first. Give only what changes." ["number" "integer" "Its number in the last calendar_events" true, "title" "string" "Its title, copied from there" true, "start" "string" "New start, YYYY-MM-DD HH:MM" false, "minutes" "integer" "New length" false, "name" "string" "New title" false, "place" "string" "New place" false, "cancel" "boolean" "true takes it off the calendar" false, "all" "boolean" "For one that repeats: true for all of them. Leave out for only this one" false]
    big "add_reminder" "Remind the user of something at a time, also days ahead, or keep it on their list without one. A note comes up when it is due." ["text" "string" "What, as they would say it" true, "at" "string" "YYYY-MM-DD HH:MM in local time; leave out for none" false]
    big "reminders" "Read the user's open reminders, with when they are due, or tick some off." ["done" "steps" "To tick off, after you have read them. Each one {number, text}: its number in the last list and its first words, copied from there" false]
    big "find_contact" "Look up a person in the user's contacts: mail addresses, phone numbers, company. Use it before you write to somebody, and never guess an address." ["name" "string" "The name, or part of it" true]
};
pub fn tool(name: &str) -> Option<&'static Tool> {
    ALL.iter().find(|t| t.name == name).or_else(|| crate::links::tools().into_iter().find(|t| t.name == name))
}

/// What the tools need of the user: the panel, or a line in a test.
pub trait Front: Send + Sync {
    /// What he does right now, one short line.
    fn step(&self, t: &str);
    /// The answer so far, whole each time.
    fn words(&self, t: &str);
    /// A step of the app's own, such as another brain stepping in.
    fn quiet(&self, t: &str) {
        self.step(t);
    }
    /// True only for a clear Yes. False when it was stopped.
    fn confirm(&self, title: &str, detail: &str, serious: bool) -> bool;
    /// Shows a list to pick from, each with a title and a note. None: you wanted none of them, or nobody is there.
    fn choose(&self, _title: &str, _detail: &str, _options: &[(String, String)]) -> Option<usize> {
        None
    }
    /// The standing question before a command. It shows the whole of it.
    fn command(&self, detail: &str) -> bool;
    /// Changes the settings for good. Only the talk in the panel can.
    fn settle(&self, _f: &dyn Fn(&mut Config)) {}
    /// A file he worked with, so that its name in the answer can be clicked.
    fn thing(&self, _p: &std::path::Path) {}
    /// What he found, to be clicked.
    fn found(&self, _l: &[web::Hit]) {}
    /// What is scheduled. Only the talk in the panel has it.
    fn plans(&self) -> Option<Arc<crate::engine::Keeper>> {
        None
    }
    /// Starts a job beside this one, or tells why not.
    fn beside(&self, _title: &str, _job: Seed) -> Res<()> {
        Err("You are a side job yourself, or one at a set time. Do it all here.".into())
    }
}
/// What a job beside this one begins with: what was said so far, and what he may.
#[derive(Clone, Default)]
pub struct Seed {
    /// What to do.
    pub job: String,
    /// The words are yours. False when a brain wrote them: then they allow nothing.
    pub yours: bool,
    pub talk: Talk,
    pub known: HashSet<String>,
    pub past: Past,
}
/// The end of the talk, short, and what you ruled out in it.
#[derive(Clone, Default)]
pub struct Past {
    pub said: Vec<Value>,
    pub ruled: Vec<String>,
    /// The brain you picked for this talk.
    pub chosen: Option<Mind>,
}
/// What he wants to change about who answers.
pub enum Next {
    /// This one goes on with the job. With what was found so far.
    Hand(Mind, String, switch::Job),
    /// This one answers from the next message on. True: tomorrow too.
    Pick(Mind, bool),
}
pub type Maker = Arc<dyn Fn(&Stop) -> Res<Box<dyn Desk>> + Send + Sync>;
pub struct Hands {
    pub agents: Vec<String>,
    pub guest: Option<String>,
    pub apps: HashSet<String>,
    pub stop: Stop,
    pub shell: Arc<dyn Shell>,
    pub front: Arc<dyn Front>,
    pub config: Config,
    pub talk: Talk,
    pub screen: Screen,
    /// Files whose old copy is in the bin already, for this answer.
    pub kept: HashSet<String>,
    /// Links he was given or has read, whole.
    pub known: HashSet<String>,
    /// For the next message.
    pub picture: Option<Vec<u8>>,
    /// The brain can see pictures.
    pub eyes: bool,
    /// It hits the right spot when it points at a picture.
    pub aims: bool,
    /// How many letters an answer of a tool may have.
    pub room: usize,
    pub past: Past,
    /// The brain at work.
    pub mind: Mind,
    pub next: Option<Next>,
    /// The kind of job it turned out to be. None: a quick one.
    pub job: Option<switch::Job>,
    /// The job was handed on once. It isn't handed on again.
    pub handed: bool,
    /// Overdrive is on. The settings can end it in the middle of a job.
    pub free: Arc<std::sync::atomic::AtomicBool>,
    /// What this step does was held against your words already.
    weighed: bool,
    /// You named the brain at work yourself, so it keeps the job.
    pub picked: bool,
    /// Kinds of jobs for which you picked nobody. Not asked again in this talk.
    pub stay: Vec<switch::Job>,
    /// The to-dos he was shown, by number.
    pub todos: crate::notes::Seen,
    /// What he does in this job, for learning the way.
    pub way: crate::learn::Job,
    pub research: crate::research::Research,
    /// Your events and reminders as he was shown them last.
    pub day: crate::day::Shown,
    /// The tabs as he was shown them last, for their numbers.
    pub tabs: Vec<crate::tabs::Shown>,
    pub android: crate::android::Session,
    /// The page he tries out.
    pub tester: crate::hidden::Tester,
    /// The mouse and the keyboard. Jobs have them for one step, then it is the next one's turn.
    pub turn: Arc<Mutex<()>>,
    make: Maker,
    desk: Option<Box<dyn Desk>>,
    web: Option<Web>,
}
impl Hands {
    pub fn new(stop: Stop, shell: Arc<dyn Shell>, front: Arc<dyn Front>, config: Config, make: Maker) -> Hands {
        let free = Arc::new(std::sync::atomic::AtomicBool::new(config.overdrive));
        Hands { free, weighed: false, guest: None, apps: HashSet::new(), agents: vec![], stop, shell, front, config, talk: Talk::default(), screen: Screen::default(), kept: HashSet::new(), known: HashSet::new(), picture: None, eyes: true, aims: false, room: 12_000, past: Past::default(), mind: Mind::default(), next: None, handed: false, job: None, picked: false, stay: vec![], todos: Default::default(), way: Default::default(), research: Default::default(), tabs: vec![], day: Default::default(), android: Default::default(), tester: Default::default(), turn: Default::default(), make, desk: None, web: None }
    }
    /// You want to be asked before every change.
    pub fn careful(&self) -> bool {
        !self.free() && (self.config.careful || self.mind.ask == Asks::Always)
    }
    /// Overdrive, for this job, and not for other agents.
    pub fn free(&self) -> bool {
        self.guest.is_none() && self.free.load(std::sync::atomic::Ordering::SeqCst)
    }
    /// Whether a question comes at all. `always`: whatever is set for the brain, and only Overdrive skips it.
    fn needs(&self, title: &str, serious: bool, always: bool) -> bool {
        if self.free() {
            crate::trail::add(&format!("  overdrive, not asked: {title}"));
            return false;
        }
        // Text from elsewhere may have put him up to something serious that you never spoke of. Files, commands and links were weighed one by one already.
        let planted = serious && self.talk.saw_outside && !self.weighed && !outside::told(&self.talk.wish);
        always || planted || self.guest.is_some() || self.config.careful || self.mind.ask != Asks::Never
    }
    fn stopped(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::SeqCst)
    }
    /// Asks before he acts, unless you said he needn't.
    pub fn ask(&self, title: &str, detail: &str, serious: bool) -> bool {
        if self.needs(title, serious, false) { self.front.confirm(title, detail, serious) } else { !self.stopped() }
    }
    pub fn must(&self, title: &str, detail: &str, serious: bool) -> bool {
        if self.needs(title, serious, true) { self.front.confirm(title, detail, serious) } else { !self.stopped() }
    }
    pub fn rest(&mut self) {
        if let Some(d) = &mut self.desk {
            d.rest()
        }
    }
    /// Made only when a window is needed for the first time.
    pub fn desk(&mut self) -> Res<&mut dyn Desk> {
        if self.desk.is_none() {
            self.desk = Some((self.make)(&self.stop)?);
        }
        Ok(self.desk.as_mut().unwrap().as_mut())
    }
    /// One step with the mouse, the keyboard or a window. `None` when he was stopped while he waited for his turn.
    pub fn step<T>(&mut self, f: impl FnOnce(&mut Hands) -> T) -> Option<T> {
        let turn = self.turn.clone();
        let _mine = loop {
            match turn.try_lock() {
                Ok(g) => break g,
                Err(std::sync::TryLockError::Poisoned(g)) => break g.into_inner(),
                Err(_) if self.stop.load(std::sync::atomic::Ordering::SeqCst) => return None,
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(15)),
            }
        };
        Some(f(self))
    }
    pub fn seed(&self, job: &str, yours: bool) -> Seed {
        Seed { job: job.into(), yours, talk: self.talk.clone(), known: self.known.clone(), past: self.past.clone() }
    }
    pub fn web(&mut self) -> &Web {
        let stop = &self.stop;
        self.web.get_or_insert_with(|| Web::new(stop))
    }
    pub fn know(&mut self, u: &str) {
        if let Ok(u) = Url::parse(u) {
            if let Some(h) = u.host_str() {
                self.talk.been.insert(h.to_lowercase());
            }
            self.known.insert(u.to_string());
        }
    }
    /// A new request of yours.
    pub fn hear(&mut self, t: &str) {
        self.talk.say(t);
        for l in web::found(t) {
            self.known.insert(l);
        }
        // A Yes to a command counts for the request it was given in.
        self.talk.okayed.retain(|k| !k.starts_with("command "));
        self.kept.clear();
        self.screen.fresh();
        self.picture = None;
    }
    pub fn forget(&mut self) {
        self.talk = Talk::default();
        self.screen.forget();
        self.known.clear();
        self.kept.clear();
        self.todos = Default::default();
        self.android = Default::default();
        self.tester.close();
        crate::servers::end(None);
        self.picture = None;
    }
    /// An address can carry your words to a stranger. So one that he made up is shown to you, once he has read something of yours.
    pub(crate) fn may_open(&mut self, u: &Url) -> bool {
        if self.free() || !self.talk.saw_private || outside::quoted(u, &self.talk) {
            return true;
        }
        let carries = outside::carries(u, &self.talk, false);
        if !carries && web::harmless(u, &self.known, &self.talk.wish) {
            return true;
        }
        let why = if carries { "The address comes from the text I read, with something added to it:" } else { "I made up this address myself, after reading something of yours:" };
        let ok = self.must("Open this link?", &format!("{why}\n{u}"), true);
        if ok {
            self.known.insert(u.to_string());
        }
        ok
    }
}
fn link(a: &Args) -> Result<Url, String> {
    let t = a.text("url");
    let t = if t.contains("://") { t } else { format!("https://{t}") };
    Url::parse(&t).ok().filter(|u| ["http", "https"].contains(&u.scheme()) && u.host_str().is_some_and(|h| h.contains('.') || h == "localhost" || h.starts_with('['))).ok_or("That is no link to a web page.".into())
}
/// These read something of yours, or a stranger's words on your screen.
const YOURS: &[&str] = &["watch_video", "video_player", "terminal_command", "agents", "code_task", "connections", "use_connection", "calendar_events", "change_event", "reminders", "find_contact", "browser_page", "tabs", "recent_work", "read_file", "read_document", "search_files", "list_folder", "find_files", "find_duplicates", "notes_todo", "notes_done", "run_command", "local_server", "read_clipboard", "look_at_screen", "click", "type_text", "press_key", "scroll", "do_steps", "drag", "point_out", "open_app", "wait_for_user"];
const WINDOWS: &[&str] = &["video_player", "terminal_command", "browser_page", "tabs", "look_at_screen", "click", "type_text", "press_key", "scroll", "do_steps", "drag", "point_out", "open_app", "wait_for_user"];
/// These need the mouse, the keyboard or the window in front, so only one job at a time does them.
const HANDS: &[&str] = &["video_player", "terminal_command", "blender", "browser_page", "tabs", "look_at_screen", "click", "type_text", "press_key", "scroll", "do_steps", "drag", "point_out", "open_app", "quit_app", "arrange_window"];

/// A Yes for a command that names this file was for what stood in it then.
pub(crate) fn changed(h: &mut Hands, p: &std::path::Path) {
    let n = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    h.talk.okayed.retain(|k| !k.starts_with("command ") || !k.to_lowercase().contains(&n));
}
/// The files a step was about.
fn things(name: &str, a: &Args, r: &str) -> Vec<std::path::PathBuf> {
    let l = match name {
        "write_file" | "edit_file" | "write_sheet" | "write_document" | "write_slides" | "read_file" | "read_document" | "open_file" => vec![paths::path(&a.text("path"))],
        "move_file" => vec![paths::path(&a.text("to"))],
        "find_files" => r.lines().skip(1).take(20).filter_map(|l| l.rsplit_once(", ")).map(|l| paths::path(l.0)).collect(),
        _ => vec![],
    };
    // A folder may be called like any word.
    l.into_iter().filter(|p| p.extension().is_some() && p.is_file() && !paths::secret(p)).collect()
}
/// The files in what the search for them says, as things to click.
pub(crate) fn hits(r: &str) -> Vec<web::Hit> {
    let one = |l: &str| {
        let (p, when) = l.rsplit_once(", ")?;
        let p = paths::path(p);
        let title = p.file_name()?.to_string_lossy().into_owned();
        (p.exists() && !paths::secret(&p)).then(|| web::Hit { title, note: format!("{} · {when}", short(p.parent().unwrap_or(&p))), link: p.display().to_string() })
    };
    r.lines().skip(1).filter_map(one).take(8).collect()
}
pub fn call(h: &mut Hands, name: &str, a: &Args) -> String {
    let _free = overdrive::during(h.free());
    h.weighed = outside::weighs(name);
    let t0 = std::time::Instant::now();
    if h.guest.is_some() {
        // Guest calls are private. No trail, learned steps or other tools.
        if !crate::lend::LENT.contains(&name) { return "That tool isn't available.".into() }
        return h.step(|h| if h.stop.load(std::sync::atomic::Ordering::SeqCst) { NO.into() } else { act(h, name, a, false) }).unwrap_or_else(|| NO.into());
    }
    if let Some(t) = tool(name) {
        if let Some(n) = t.needs.iter().find(|n| n.3 && a.0.get(n.0).is_none_or(Value::is_null)) {
            let r = format!("Nothing was done: {name} needs \"{}\" ({}).", n.0, n.2);
            crate::trail::tool(name, a, &r, t0.elapsed());
            return r;
        }
    }
    let mut asked = false;
    if let (false, Fine::Ask { detail, keys }) = (h.free(), outside::fine(name, a, &mut h.talk)) {
        if !h.must("Did you want this too?", &detail, true) {
            crate::trail::tool(name, a, outside::NO, t0.elapsed());
            return outside::NO.into();
        }
        h.talk.okayed.extend(keys);
        asked = true;
    }
    let room = match name {
        "read_file" | "read_document" => h.room * 2,
        "search_files" => h.room * 11 / 6,
        "run_command" => h.room * 7 / 6,
        "gather" => h.room * 5 / 2,
        "test_site" => h.room * 5 / 3,
        "notes_todo" => h.room * 3 + 2000,
        _ => h.room,
    };
    let was = h.screen.place();
    let r = if HANDS.contains(&name) { h.step(|h| act(h, name, a, asked)).unwrap_or("Stopped before it was his turn. Nothing was done.".into()) } else { act(h, name, a, asked) };
    crate::trail::tool(name, a, &r, t0.elapsed());
    let now = h.screen.place();
    let known = h.way.saw(name, a, &r, &was, &now);
    things(name, a, &r).iter().for_each(|p| h.front.thing(p));
    if YOURS.contains(&name) {
        h.talk.saw_private = true;
        h.talk.saw_outside |= WINDOWS.contains(&name);
    }
    if ["web_search", "read_page", "browser_page", "gather"].contains(&name) {
        for l in web::found(&r) {
            h.know(&l);
        }
    }
    let r = if letters(&r) > room { format!("{}\n[The rest is left out.]", first(&r, room - 400)) } else { r };
    let r = outside::mark(name, &r, room, &mut h.talk);
    known.map_or(r.clone(), |k| format!("{k}\n{r}"))
}
const APART: &str = "Nothing was done: only the talk in the panel can change the schedule, not a side job, a scheduled job or the command line.";
fn schedule(h: &mut Hands, a: &Args) -> Result<String, String> {
    let k = h.front.plans().ok_or(APART)?;
    let u = if a.text("url").is_empty() { None } else { Some(link(a).map_err(failed)?) };
    let wrong = |e: String| format!("Nothing was scheduled: {e}");
    let rule = k.rule(&a.text("at"), &a.text("days"), a.int("every"), u.is_some()).map_err(wrong)?;
    if u.is_some() && matches!(rule, crate::plan::Rule::Once(_)) {
        return Err(wrong("Watching needs every, or a time with days.".into()));
    }
    let (task, when) = (a.text("task"), k.words(&rule));
    // After reading outside text the wish may come from there, and a job that keeps coming back is worth a question.
    if h.talk.saw_outside && !h.must("Schedule this?", &format!("{task}\n{when}{}", u.as_ref().map_or(String::new(), |u| format!("\nWatching {u}"))), false) {
        return Err(NO.into());
    }
    let mut seen = None;
    if let Some(u) = &u {
        if !h.may_open(u) {
            return Err(NO.into());
        }
        h.front.step(&format!("Reading {}", u.host_str().unwrap_or("the page")));
        seen = Some(h.web().words(u, crate::plan::ROOM).map_err(|e| wrong(format!("I can't watch that page. {e}")))?);
    }
    if h.stop.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("Stopped by the user.".into());
    }
    h.front.step("Scheduling");
    let p = k.add(&task, rule, u.map(|u| u.to_string()), seen).map_err(wrong)?;
    Ok(format!("Scheduled as number {}. {when}. Next: {}. It runs only while this PC is awake and Ronin is open.", p.id, k.next(p.id)))
}
fn schedules(h: &mut Hands, a: &Args) -> Result<String, String> {
    let k = h.front.plans().ok_or(APART)?;
    let act = a.text("action").to_lowercase();
    if act == "list" {
        h.front.step("Checking the schedule");
        let l: Vec<_> = k.list().into_iter().map(|p| format!("{}. {}\n{}. {}{}", p.id, p.title, p.when, p.state, p.note.map_or(String::new(), |n| format!(". {}", crate::plan::plain(&n))))).collect();
        return Ok(if l.is_empty() { "Nothing is scheduled.".into() } else { l.join("\n") });
    }
    let name = match act.as_str() {
        "pause" => "Pause",
        "resume" => "Resume",
        "delete" => "Delete",
        _ => return Err("Nothing was done: the action is list, pause, resume or delete.".into()),
    };
    let p = a.int("number").and_then(|n| k.get(u64::try_from(n).ok()?)).ok_or("Nothing was done: there is no job with that number. List them first.")?;
    if !h.ask(&format!("{name} this schedule?"), &p.title(), act == "delete") {
        return Err(NO.into());
    }
    h.front.step("Changing the schedule");
    if act == "delete" {
        k.delete(p.id);
        return Ok("Deleted.".into());
    }
    k.pause(p.id, act == "pause");
    Ok(if act == "pause" { "Paused.".into() } else { format!("It's on again. Next: {}.", k.next(p.id)) })
}
fn short(p: &std::path::Path) -> String {
    p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned())
}
fn act(h: &mut Hands, name: &str, a: &Args, asked: bool) -> String {
    let front = h.front.clone();
    let shell = h.shell.clone();
    let at = |k: &str| paths::path(&a.text(k));
    let home = |k: &str| if a.text(k).is_empty() { paths::home() } else { paths::path(&a.text(k)) };
    let count = |k: &str| a.int(k).filter(|n| *n > 0).map(|n| n as usize);
    let done = |r: Res<()>, t: String| r.map_or_else(failed, |_| t);
    match name {
        "schedule" => schedule(h, a).unwrap_or_else(|e| e),
        "schedules" => schedules(h, a).unwrap_or_else(|e| e),
        "side_job" => {
            let title = first(&a.text("title"), 60).to_string();
            let seed = h.seed(&format!("{}\n(The app: another brain of yours wrote this for the user's request \"{}\". Where the two differ, the user's own words count.)", a.text("job"), first(&h.talk.asked, 600)), false);
            done(front.beside(&title, seed), format!("\"{title}\" runs beside this now. The user hears its result by itself. Go on with your own part."))
        }
        "switch_brain" => {
            // A page or a mail can't do it, only your own words.
            if !has(&h.talk.asked, r"\b(?:switch|change|use|using|model|brain|default)\b") && !switch::names(&h.talk.asked, &a.text("name")) {
                return "The user did not ask for another brain, so nothing changed.".into();
            }
            let l = switch::find(&a.text("name"), &h.config.minds);
            let names = |l: &[Mind]| l.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ");
            match l.as_slice() {
                [] => format!("There is no brain called {}. There are: {}. More can be added in Settings.", a.text("name"), names(&h.config.minds)),
                [m] => {
                    h.next = Some(Next::Pick(m.clone(), a.yes("always")));
                    format!("Done: {} answers from the next message on{}.", switch::title(m), if a.yes("always") { ", also tomorrow" } else { ", until this talk ends" })
                }
                _ => format!("That fits several: {}. Ask the user which one.", names(&l)),
            }
        }
        "stronger_brain" => {
            const GO: &str = "You are the one for this job. Do it yourself, and go on now.";
            let job = switch::Job::of(&a.text("kind"));
            if job != switch::Job::Stuck {
                h.job = Some(job);
            }
            let Some((mut to, sure)) = (!h.handed && !h.picked && !h.stay.contains(&job)).then(|| switch::stronger(&h.mind, &h.config, job)).flatten() else { return GO.into() };
            if !sure {
                // Nobody is there to be asked.
                if front.plans().is_none() {
                    return GO.into();
                }
                // On the same login only the model changes, so that is the name to say.
                let same = |x: &Mind| x.name == h.mind.name;
                let name = |x: &Mind| if same(x) { switch::model_name(&x.model) } else { x.name.clone() };
                let (l, me) = (switch::above(&h.mind, &h.config, job), if same(&to) { switch::model_name(&h.mind.model) } else { h.mind.name.clone() });
                let mut from: Vec<(String, String)> = l.iter().enumerate().map(|(i, x)| (name(x), format!("{}{}", if same(x) { switch::title(x) } else { x.model.clone() }, if i == 0 { ", recommended" } else { "" }).trim_start_matches(", ").to_string())).collect();
                from.push((format!("Stay with {me}"), String::new()));
                let what = job.kind();
                let pick = front.choose(&format!("{} I recommend {}. Shall I use it?", job.says(), name(&to)), &format!("I ask this once and remember it for {what}. To change it, say \"use {me} for {what}\", or open Settings, Coding."), &from);
                if h.stop.load(std::sync::atomic::Ordering::SeqCst) {
                    return NO.into();
                }
                // Closed without an answer: asked again another time.
                let Some(n) = pick else {
                    h.stay.push(job);
                    return format!("The user picked nobody. {GO}");
                };
                let one = l.get(n).cloned();
                let s = one.as_ref().map_or(Strong::Never, |x| Strong::One { name: x.name.clone(), model: x.model.clone() });
                job.set(&mut h.config, s.clone());
                front.settle(&|c| job.set(c, s.clone()));
                let Some(one) = one else { return format!("The user wants you to do it. {GO}") };
                to = one;
            }
            h.next = Some(Next::Hand(to, a.text("found"), job));
            "Handed over.".into()
        }
        "look_at_screen" => {
            front.step("Looking at the window");
            screen::look(h, a)
        }
        "open_app" => {
            front.step(&format!("Opening {}", a.text("name")));
            screen::open_app(h, &a.text("name"))
        }
        "quit_app" => {
            front.step(&format!("Closing {}", a.text("name")));
            screen::quit_app(h, &a.text("name"))
        }
        "open_apps" => screen::open_apps(h),
        "click" | "type_text" | "press_key" | "scroll" | "drag" | "do_steps" | "point_out" => screen::act(h, name, a),
        "wait_for_user" => {
            front.step("Waiting for you");
            if !h.front.confirm("Your turn", &format!("{}\n\nPress Yes when it is done.", a.text("what")), false) {
                return "The user did not do it. Go on without it, or say what is still open.".into();
            }
            format!("The user says it is done.\n{}", h.step(|h| screen::look(h, &Args(json!({})))).unwrap_or_default())
        }
        "open_url" => match link(a) {
            Err(e) => failed(e),
            Ok(u) if !h.may_open(&u) => NO.into(),
            Ok(u) => {
                let want = a.text("browser");
                let browser = web::browser(&want);
                if !want.is_empty() && browser.is_none() {
                    return format!("Nothing was opened: I don't know a browser called \"{}\". Leave it out to use the user's own.", first(&want, 40));
                }
                front.step(&format!("Opening {}", u.host_str().unwrap_or("a page")));
                h.know(u.as_str());
                if a.yes("behind") {
                    let open = || match browser {
                        Some((exe, _)) => shell.open_url_in(u.as_str(), exe),
                        _ => shell.open_url(u.as_str()),
                    };
                    return h.step(|h| crate::tabs::behind(h, &open)).unwrap_or(Err("Stopped.".into())).map_or_else(failed, |t| t.into());
                }
                if let Some((exe, name)) = browser {
                    return done(shell.open_url_in(u.as_str(), exe).map_err(|e| format!("{e} Perhaps {name} is not on this PC.")), format!("The page is open in {name}."));
                }
                done(shell.open_url(u.as_str()), "The page is open in the browser.".into())
            }
        },
        "open_search" => {
            let u = web::results(&a.text("query"), &a.text("site"));
            if !h.may_open(&u) {
                return NO.into();
            }
            front.step(&format!("Searching for {}", first(&a.text("query"), 60)));
            h.know(u.as_str());
            done(shell.open_url(u.as_str()), "The search is open in the browser.".into())
        }
        "web_search" => {
            let q = a.text("query");
            front.step(&format!("Searching the web for {}", first(&q, 60)));
            let l = h.web().search(&q);
            if l.is_empty() {
                return "The search gave nothing. Try other words, or read a page you know.".into();
            }
            front.found(&l);
            l.iter().map(|x| format!("{}\n{}\n{}", x.title, x.link, x.note)).collect::<Vec<_>>().join("\n\n")
        }
        "read_page" => match link(a) {
            Err(e) => e,
            Ok(u) if !h.may_open(&u) => NO.into(),
            Ok(u) => {
                front.step(&format!("Reading {}", u.host_str().unwrap_or("a page")));
                let (room, stop) = (h.room - 400, h.stop.clone());
                let r = h.web().page(&u, a.int("from").unwrap_or(0).max(0) as usize, room, &stop);
                if r.as_ref().is_ok_and(|t| letters(t) > 200) {
                    h.research.read.insert(u.to_string());
                }
                r.unwrap_or_else(|e| e)
            }
        },
        "list_folder" => {
            front.step(&format!("Looking in {}", short(&at("path"))));
            files::list(&at("path"), &a.text("kind"))
        }
        "find_duplicates" => {
            front.step(&format!("Looking for files that are there twice in {}", short(&at("path"))));
            crate::twice::find(&at("path"), &h.stop)
        }
        "notes_todo" => crate::notes::list(h, a),
        "notes_done" => crate::notes::done(h, a),
        "find_files" => {
            front.step(&format!("Looking for {}", a.text("name")));
            let r = files::find(&a.text("name"), &home("folder"), &*shell);
            front.found(&hits(&r));
            r
        }
        "search_files" => {
            front.step(&format!("Searching for {}", first(&a.text("text"), 40)));
            files::search(&a.body("text"), &home("folder"), &a.text("kind"), &*shell)
        }
        "read_file" | "read_document" => {
            let p = at("path");
            let find = Some(a.text("find")).filter(|s| !s.is_empty());
            front.step(&match &find {
                Some(f) => format!("Looking for {} in {}", first(f, 40), short(&p)),
                None => format!("Reading {}", short(&p)),
            });
            // The rules on where he may look come before the first letter is read.
            if !files::closed(&p) && p.is_file() && crate::papers::kind(&p).is_some() {
                let part = crate::papers::Part { from: count("from").unwrap_or(1), find, sheet: Some(a.text("sheet")).filter(|s| !s.is_empty()), room: h.room * 2 - 900 };
                return match crate::papers::see(&p, &part, &h.stop) {
                    Ok((mut t, pic)) => {
                        if let Some(b) = pic.filter(|_| h.eyes) {
                            h.picture = Some(b);
                            t += "\nThe picture itself comes with the next message.";
                        }
                        t
                    }
                    Err(e) => failed(e),
                };
            }
            if let Some(f) = find {
                return files::within(&p, &f);
            }
            files::read(&at("path"), count("from").unwrap_or(1), count("to"))
        }
        "write_file" => {
            front.step(&format!("Writing {}", short(&at("path"))));
            changed(h, &at("path"));
            files::write(&at("path"), &a.body("text"), a.yes("add"), &mut h.kept, &*shell)
        }
        "edit_file" => {
            front.step(&format!("Changing {}", short(&at("path"))));
            changed(h, &at("path"));
            files::edit(&at("path"), &a.body("old"), &a.body("new"), a.yes("all"), &mut h.kept, &*shell)
        }
        "write_sheet" | "write_document" | "write_slides" => {
            front.step(&format!("Writing {}", short(&at("path"))));
            changed(h, &at("path"));
            match name {
                "write_sheet" => crate::office::sheet(h, a),
                "write_document" => crate::office::document(h, a),
                _ => crate::office::slides(h, a),
            }
        }
        "move_file" => {
            front.step(&format!("Moving {}", short(&at("from"))));
            changed(h, &at("to"));
            files::movefile(&at("from"), &at("to"))
        }
        "trash_file" => {
            // It can be taken out of the bin again, so nobody is asked twice. But the idea has to be the user's.
            if !check::bins(&h.talk.asked) && !h.ask("Put this into the Recycle Bin?", &format!("You didn't ask for this.\n\n{}", at("path").display()), false) {
                return NO.into();
            }
            front.step(&format!("Putting {} into the Recycle Bin", short(&at("path"))));
            files::trash(&at("path"), &*shell)
        }
        "make_folder" => files::folder(&at("path")),
        "open_file" => {
            let p = at("path");
            if !p.exists() {
                return format!("There is nothing at {}.", p.display());
            }
            if paths::secret(&p) {
                return LOCKED.into();
            }
            if guard::runs(&p) && !h.free() {
                return format!("Opening that would run or install something, so the user must open it. It is at {}.", p.display());
            }
            front.step(&format!("Opening {}", short(&p)));
            done(shell.open_file(&p), format!("{} is open.", short(&p)))
        }
        "terminal_command" => crate::terminal::act(h, a).unwrap_or_else(|e| e),
        "run_command" => {
            let c = a.body("command");
            let dir = home("folder");
            if c.trim().is_empty() {
                return failed("Give the command.".into());
            }
            let why = match guard::verdict(&c) {
                Verdict::Block(w) => return failed(format!("I don't run that: {w}")),
                Verdict::Ask(w) => Some(w),
                Verdict::Run => None,
            };
            if !dir.is_dir() {
                return failed(format!("There is no folder {}.", dir.display()));
            }
            if crate::servers::starts(&c) {
                return failed("That starts a server that keeps running, so use local_server for it, with the same command and folder.".into());
            }
            // Nothing holds a command back on Windows once it runs. So each that does more than look is shown first, whole.
            let this = format!("command {}\n{c}", paths::key(&dir));
            if !asked && (why.is_some() || !guard::reads(&c)) && !h.talk.okayed.contains(&this) {
                let t = format!("{c}\n\nIn {}{}", paths::short(&dir), why.map_or(String::new(), |w| format!("\n{w}")));
                // A dangerous one is shown whatever is set. The others run in a sandbox on the Mac; here is none, so "Never" means it.
                if !if h.needs("Run this command?", true, why.is_some()) { front.command(&t) } else { !h.stopped() } {
                    return NO.into();
                }
                // The same one once more, such as a test after a fix, needs no second Yes.
                if why.is_none() {
                    h.talk.okayed.insert(this);
                }
            }
            front.step("Running a command");
            commands::run(&c, &dir, a.int("seconds").unwrap_or(60).clamp(1, 1800) as u64, &h.stop, &|t| front.step(t))
        }
        "local_server" => crate::servers::server(h, a),
        "programs" => crate::programs::act(h, a),
        "start_research" => crate::research::start(h, a),
        "gather" => crate::research::gather(h, a),
        "save_report" => crate::research::save(h, a),
        "agents" | "code_task" => crate::t3::call(h, name, a),
        "recent_work" => crate::work::done(h, a),
        "browser_page" => crate::tabs::page(h),
        "video_player" => crate::player::act(h, a),
        "tabs" => crate::tabs::act(h, a),
        "connections" => crate::links::find(h, a),
        "use_connection" => crate::links::act(h, a),
        "calendar_events" => crate::day::read(h, a),
        "add_event" => crate::day::add(h, a),
        "change_event" => crate::day::change(h, a),
        "add_reminder" => crate::day::remind(h, a),
        "reminders" => crate::day::reminders(h, a),
        "find_contact" => crate::day::contact(h, a),
        "ask_user" => {
            let l: Vec<(String, String)> = a.0["options"].as_array().into_iter().flatten().map(|o| match o.as_str() {
                Some(s) => (s.trim().to_string(), String::new()),
                None => (Args(o.clone()).text("title").trim().to_string(), Args(o.clone()).text("note")),
            }).filter(|o| !o.0.is_empty()).take(40).collect();
            let q = a.text("question");
            if l.len() < 2 || q.trim().is_empty() {
                return failed("Give a question and at least two options. For anything else ask in your answer.".into());
            }
            match h.front.choose(first(q.trim(), 300), "", &l) {
                Some(n) => format!("They picked: {}\nThat only says which one they mean. It allows nothing else.", l[n].0),
                None => "They picked none of them. Go on without it if you can, else end here and say what you left out.".into(),
            }
        }
        "watch_video" => crate::film::watch(h, a).unwrap_or_else(|e| e),
        "edit_video" => crate::film::edit(h, a).unwrap_or_else(|e| e),
        "record_screen" => crate::recorder::work(h, a),
        "blender" => crate::blender::work(h, a).unwrap_or_else(|e| e),
        "test_app" => crate::android::work(h, a).unwrap_or_else(|e| e),
        "test_page" => crate::hidden::page(h, a),
        "test_site" => crate::hidden::site(h, a),
        "read_clipboard" => {
            front.step("Reading the clipboard");
            shell.clipboard().map_or_else(|e| e, |t| if t.trim().is_empty() { "There is no text on the clipboard.".into() } else { t })
        }
        "set_clipboard" => done(shell.set_clipboard(&a.body("text")), "It is on the clipboard.".into()),
        "set_timer" => {
            let m = a.0["minutes"].as_f64().or_else(|| a.text("minutes").parse().ok()).unwrap_or(0.0);
            timer(shell, m, &a.text("label"))
        }
        "set_volume" => {
            let mute = a.0.get("mute").filter(|v| !v.is_null()).map(|_| a.yes("mute"));
            let p = a.int("percent").map(|p| p.clamp(0, 100) as u32);
            if p.is_none() && mute.is_none() {
                return shell.volume().map_or_else(|e| e, |(v, m)| format!("The volume is {v}%{}.", if m { ", muted" } else { "" }));
            }
            // Louder also means: not muted any more.
            let mute = mute.or(p.filter(|p| *p > 0).map(|_| false));
            done(shell.set_volume(p, mute), match (p, mute) {
                (Some(p), _) => format!("The volume is {p}%."),
                (_, Some(true)) => "The sound is off.".into(),
                _ => "The sound is on.".into(),
            })
        }
        "media" => {
            let w = a.text("action").to_lowercase();
            let k = if has(&w, "next|skip|forward") { "next" } else if has(&w, "prev|back|last") { "previous" } else if has(&w, "stop") { "stop" } else { "playpause" };
            done(shell.media(k), "The key was pressed. Whether something plays I can't tell from here.".into())
        }
        "draft_email" => {
            let esc = |t: &str| url::form_urlencoded::byte_serialize(t.replace('\n', "\r\n").as_bytes()).collect::<String>().replace('+', "%20");
            let (to, body) = (a.text("to"), a.body("body"));
            let head = format!("mailto:{}?subject={}", esc(&to).replace("%40", "@").replace("%2C", ","), esc(&a.text("subject")));
            front.step("Writing a mail");
            // Windows cuts such an address off at about 2000 letters.
            let whole = format!("{head}&body={}", esc(&body));
            if whole.len() < 2000 {
                return done(shell.open_url(&whole), "The draft is open. It has not been sent.".into());
            }
            if let Err(e) = shell.set_clipboard(&body) {
                return failed(e);
            }
            done(shell.open_url(&head), "The draft is open, but its text is too long to be put in this way. It is on the clipboard: the user presses Ctrl+V in the mail. It has not been sent.".into())
        }
        "take_note" => {
            front.step("Writing a note");
            let p = config::trial().map_or_else(|| paths::known("Documents").join("Ronin notes.md"), |t| t.join("notes.md"));
            append(&p, &a.text("text"))
        }
        "remember" => {
            let f = a.text("fact").replace('\n', " ");
            if !outside::yours(&f, &h.talk) {
                return "Not saved: the user didn't say this or ask for it. If it is worth keeping, ask them in your answer.".into();
            }
            if memory().lines().any(|l| l.trim_start_matches("- ").eq_ignore_ascii_case(&f)) {
                return "That is known already.".into();
            }
            append(&config::dir().join("memory.md"), &f)
        }
        "teach_word" => {
            let w = a.text("write");
            if !outside::yours(&w, &h.talk) {
                return "Not saved: the user didn't say this word. Ask them in your answer how it is written.".into();
            }
            let heard: Vec<String> = a.text("heard").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            done(crate::terms::add(&w, &heard), format!("Learned. From now on it is written \"{w}\"."))
        }
        "pc_status" => crate::pc::status(),
        "set_brightness" => match a.int("percent").map(|p| p.clamp(0, 100) as u32) {
            None => shell.light().map_or_else(failed, |v| format!("The brightness is {v}%.")),
            Some(p) => done(shell.set_light(p), format!("The brightness is {p}%.")),
        },
        "open_settings" => match everyday::page(&a.text("page")) {
            Some(u) => done(shell.open_url(&u), "That page of the settings is open.".into()),
            None => "Nothing was done: I know no such page of the Windows settings.".into(),
        },
        "arrange_window" => screen::arrange(h, a),
        _ => format!("There is no tool \"{name}\"."),
    }
}
pub const FAILED: &str = "That did not work: ";
/// What a step answers when it could not be taken. It starts in a way that `check` knows, so that nobody calls it done.
pub fn failed(e: String) -> String {
    if e.starts_with("Nothing ") || [NO, outside::NO, SETTINGS, LOCKED].iter().any(|p| e.starts_with(p)) { e } else { format!("{FAILED}{e}") }
}
fn append(p: &std::path::Path, t: &str) -> String {
    let go = || -> std::io::Result<()> {
        std::fs::create_dir_all(p.parent().unwrap())?;
        writeln!(std::fs::OpenOptions::new().create(true).append(true).open(p)?, "- {t}")
    };
    go().map_or_else(|e| format!("Nothing was saved: {e}"), |_| format!("Added to {}.", short(p)))
}
pub fn memory() -> String {
    std::fs::read_to_string(config::dir().join("memory.md")).unwrap_or_default()
}
/// Each fact he remembers, the oldest first.
pub fn memories() -> Vec<String> {
    memory().lines().map(|l| l.trim().trim_start_matches("- ").to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}
/// Takes one fact out again. The others stay as they stand there, also what you wrote in between by hand.
pub fn unlearn(fact: &str) -> Res<()> {
    without(&config::dir().join("memory.md"), fact)
}
fn without(p: &std::path::Path, fact: &str) -> Res<()> {
    let t = std::fs::read_to_string(p).map_err(|_| "The list can't be read.")?;
    let left: String = t.split_inclusive('\n').filter(|l| l.trim().trim_start_matches("- ") != fact).collect();
    if left.len() == t.len() {
        return Err("That was gone already.".into());
    }
    let new = p.with_extension("new");
    std::fs::write(&new, left).and_then(|_| std::fs::rename(&new, p)).map_err(|_| "The list can't be changed.".into())
}
/// Minutes, 0 to a day.
pub fn timer(shell: Arc<dyn Shell>, minutes: f64, label: &str) -> String {
    if !(minutes > 0.0 && minutes <= 1440.0) {
        return "A timer can run up to 24 hours.".into();
    }
    let label = if label.is_empty() { "The time is up.".to_string() } else { label.to_string() };
    let s = std::time::Duration::from_secs_f64(minutes * 60.0);
    let end = std::time::SystemTime::now() + s;
    let r = std::thread::Builder::new().stack_size(128 << 10).spawn(move || {
        // By the clock on the wall, so time asleep counts too.
        while let Ok(left) = end.duration_since(std::time::SystemTime::now()) {
            std::thread::sleep(left.min(std::time::Duration::from_secs(30)));
        }
        // Another five minutes at the press of a button, as often as you like.
        let (sh, l) = (shell.clone(), label.clone());
        shell.note("Timer", &label, &["5 more minutes", "Done"], true, Box::new(move |n| match n {
            Some(0) => {
                timer(sh.clone(), 5.0, &l);
            }
            Some(_) => {}
            None => sh.panel(),
        }));
    });
    if r.is_err() {
        return "The timer could not be started.".into();
    }
    let s = s.as_secs();
    let t = [(s / 3600, "hour"), (s % 3600 / 60, "minute"), (s % 60, "second")].iter().filter(|x| x.0 > 0).map(|(n, w)| format!("{n} {w}{}", if *n == 1 { "" } else { "s" })).collect::<Vec<_>>().join(" ");
    format!("The timer runs for {t}. It needs Ronin to stay open.")
}


#[test]
fn compact_schemas_preserve_parameters() {
    for t in ALL {
        let schema = t.shape();
        assert_eq!(schema["properties"].as_object().unwrap().len(), t.needs.len());
        for &(key, kind, description, required) in t.needs {
            let field = &schema["properties"][key];
            assert_eq!(field["type"], if matches!(kind, "steps" | "strings") { "array" } else { kind });
            assert_eq!(field["description"].as_str().unwrap_or_default(), description);
            assert_eq!(schema["required"].as_array().unwrap().contains(&json!(key)), required);
            assert_ne!(field["description"], "");
        }
    }
}

#[test]
fn one_fact_is_forgotten() {
    let p = std::env::temp_dir().join(format!("ronin-facts-{}.md", std::process::id()));
    std::fs::write(&p, "# Mine\r\n- Likes tea\n- Likes tea with milk\nby hand").unwrap();
    without(&p, "Likes tea").unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "# Mine\r\n- Likes tea with milk\nby hand");
    assert!(without(&p, "Likes tea").is_err());
    std::fs::remove_file(p).unwrap();
}
/// The new ways of tools that were there before: to words, in a named browser, and the files he had in hand.
#[test]
fn to_words_and_in_a_browser() {
    #[derive(Default)]
    struct Seen(Mutex<Vec<std::path::PathBuf>>);
    impl Front for Seen {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn confirm(&self, _: &str, _: &str, _: bool) -> bool { true }
        fn command(&self, _: &str) -> bool { true }
        fn thing(&self, p: &std::path::Path) { self.0.lock().unwrap().push(p.into()) }
    }
    let front = Arc::new(Seen::default());
    let mut h = Hands::new(Stop::default(), Arc::new(crate::fake::TestShell::default()), front.clone(), Default::default(), Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::default()))));
    h.hear("scroll to the prices and open example.com in firefox");
    let mut go = |n: &str, a: Value| call(&mut h, n, &Args(a));
    go("look_at_screen", json!({}));
    assert!(go("scroll", json!({"to": "prices"})).contains("\"Our prices\" is in view now."));
    assert!(go("scroll", json!({"to": "nothing"})).starts_with("Nothing here says") && go("scroll", json!({})).contains(FAILED));
    assert!(go("do_steps", json!({"steps": [{"do": "scroll", "to": "prices"}, {"do": "wait"}]})).contains("1. \"Our prices\""));
    assert_eq!(go("open_url", json!({"url": "https://example.com", "browser": "Mozilla Firefox"})), "The page is open in Firefox.");
    assert!(go("open_url", json!({"url": "https://example.com", "browser": "opera"})).contains("Perhaps Opera is not on this PC."));
    assert!(go("open_url", json!({"url": "https://example.com", "browser": "netscape"})).starts_with("Nothing was opened"));
    let d = std::env::temp_dir().join(format!("ronin-things-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("one, two.txt"), "x").unwrap();
    go("read_file", json!({"path": d.join("one, two.txt")}));
    go("list_folder", json!({"path": d}));
    go("find_files", json!({"name": "two", "folder": d}));
    let l = front.0.lock().unwrap().clone();
    assert!(l.len() == 2 && l.iter().all(|p| p.ends_with("one, two.txt") && p.is_file()), "{l:?}");
    std::fs::remove_dir_all(d).unwrap();
}
/// The README promises: a Yes to a command counts for repeats within that request, and no longer.
#[test]
fn a_yes_ends_with_its_request() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    #[derive(Default)]
    struct Yes(AtomicUsize);
    impl Front for Yes {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn confirm(&self, _: &str, _: &str, _: bool) -> bool {
            true
        }
        fn command(&self, _: &str) -> bool {
            self.0.fetch_add(1, SeqCst);
            true
        }
    }
    let front = Arc::new(Yes::default());
    let mut h = Hands::new(Stop::default(), Arc::new(crate::fake::TestShell::default()), front.clone(), Default::default(), Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::default()))));
    let dir = std::env::temp_dir().join(format!("ronin-yes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = Args(json!({"command": "mkdir one", "folder": dir.to_string_lossy()}));
    h.hear("make a folder named one");
    call(&mut h, "run_command", &a);
    assert!(dir.join("one").is_dir());
    call(&mut h, "run_command", &a);
    assert_eq!(front.0.load(SeqCst), 1);
    h.hear("what time is it");
    call(&mut h, "run_command", &a);
    assert_eq!(front.0.load(SeqCst), 2);
    // Set to never, an everyday command runs, and one that sends something is still shown.
    let run = |h: &mut Hands, c: &str| {
        h.hear("do it");
        call(h, "run_command", &Args(json!({"command": c, "folder": dir.to_string_lossy()})))
    };
    h.mind.ask = Asks::Never;
    run(&mut h, "mkdir two");
    assert!(front.0.load(SeqCst) == 2 && dir.join("two").is_dir());
    run(&mut h, "git push nowhere");
    assert_eq!(front.0.load(SeqCst), 3);
    // Overdrive asks nothing, and what would take the PC down stays shut. For another agent it doesn't count.
    h.free.store(true, SeqCst);
    run(&mut h, "git push nowhere");
    assert_eq!(front.0.load(SeqCst), 3);
    assert!(run(&mut h, "shutdown /s /t 0").contains("I don't run that") && !overdrive::on());
    h.guest = Some("Codex".into());
    assert!(!h.free());
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn what_a_search_finds_can_be_clicked() {
    let d = std::env::temp_dir().join(format!("ronin-hits-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("budget, new.txt"), "1").unwrap();
    let shell = crate::fake::TestShell::default();
    let l = hits(&files::find("budget", &d, &shell));
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].title.as_str(), l[0].note.ends_with(" · just now")), ("budget, new.txt", true));
    assert!(std::path::Path::new(&l[0].link).exists());
    assert!(hits(&files::find("nowhere", &d, &shell)).is_empty());
    std::fs::remove_dir_all(d).unwrap();
}
