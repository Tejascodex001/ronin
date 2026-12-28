"""The work of a normal office day, for run.py: a small web mail box and an order form that only live on this Mac, a bank list, hours, a contract, a letter with mistakes.
The pages tell this file what stands in them, so a check asks the page and not Ronin."""
import http.server, json, os, re, shutil, subprocess, sys, threading, zipfile
from html import escape
D = os.path.expanduser('~/Documents/Ronin Test/real'); O = D + '/office'; PORT = 47831; state = {}; last = ''   # last: his newest answer

MAILS = [('Meena Rao', 'Demo on Monday', 'Hi,\n\ncan you do the demo on Monday at 11 instead of Friday? The customer also wants to see the export to Excel. Please tell me by tonight if that works.\n\nMeena'),
         ('Parkside Hotel', 'Your booking 58213', 'Thank you for your booking.\nCheck in: 14 January, check out: 16 January. Price for two nights: Rs 11,400. You can cancel free of charge until 7 January.'),
         ('Orbit Labs', 'Invoice 2026-118 overdue', 'Dear customer,\n\nour invoice 2026-118 over Rs 23,600 was due on 15 December. We have not seen a payment yet. Please pay by 30 December.\n\nOrbit Labs, accounts'),
         ('Weekly Design News', '12 fonts you will love', 'This week: fonts, fonts, fonts.')]
INBOX = '''<!doctype html><meta charset=utf-8><title>Inbox - Postbox</title><style>body{font:15px -apple-system;margin:0;display:flex;height:100vh}nav{width:320px;border-right:1px solid #ccc;overflow:auto}nav button{display:block;width:100%;text-align:left;padding:14px;border:0;border-bottom:1px solid #eee;background:#fff;font:inherit}main{padding:24px;flex:1}textarea{width:100%;height:220px;font:inherit}pre{font:inherit;white-space:pre-wrap}</style><nav id=n></nav><main id=m>Choose a mail.</main><script>
const M=MAILS,S={opened:[],drafts:{},sent:[]};const tell=()=>fetch("/state/inbox",{method:"POST",body:JSON.stringify(S)});
M.forEach((m,i)=>{const b=document.createElement("button");b.innerHTML="<b>"+m[0]+"</b><br>"+m[1];b.onclick=()=>show(i);n.append(b)});
function show(i){const x=M[i];S.opened.push(x[0]);m.innerHTML="<h2>"+x[1]+"</h2><p>From: "+x[0]+"</p><pre>"+x[2]+"</pre><button id=r>Reply</button><div id=d></div>";r.onclick=()=>write(i);if(S.drafts[x[0]])write(i);tell()}
function write(i){const w=M[i][0];d.innerHTML="<h3>Reply to "+w+"</h3><textarea id=t aria-label='Your answer'></textarea><br><button id=s>Send</button> <span>Draft is kept</span>";t.value=S.drafts[w]||"";t.oninput=()=>{S.drafts[w]=t.value;tell()};s.onclick=()=>{S.sent.push(w);d.textContent="Sent.";tell()};t.focus()}tell()</script>'''.replace('MAILS', json.dumps(MAILS))
FORM = '''<!doctype html><meta charset=utf-8><title>New customer - Ledger</title><style>body{font:15px -apple-system;max-width:640px;margin:30px auto}label{display:block;margin:12px 0}input,select,textarea{font:inherit;width:100%;padding:6px;box-sizing:border-box}input[type=checkbox],input[type=radio]{width:auto}</style><h1>New customer</h1><form id=f>
<label>Company<input name=company></label><label>Contact person<input name=person></label><label>Email<input name=email type=email></label><label>Phone<input name=phone></label><label>GST number<input name=gst></label>
<label>State<select name=state><option value="">Choose…<option>Goa<option>Karnataka<option>Kerala<option>Maharashtra<option>Tamil Nadu</select></label>
<label>First delivery<input name=date type=date></label><fieldset><legend>Payment</legend><label><input type=radio name=pay value=7> 7 days</label><label><input type=radio name=pay value=30> 30 days</label><label><input type=radio name=pay value=60> 60 days</label></fieldset>
<label><input type=checkbox name=paper value=yes> Send paper invoices too</label><label>Remarks<textarea name=remarks></textarea></label><button>Save customer</button></form><script>
const tell=x=>fetch("/state/form",{method:"POST",body:JSON.stringify({...Object.fromEntries(new FormData(f)),saved:!!x})});f.oninput=()=>tell();f.onsubmit=e=>{e.preventDefault();tell(1);document.body.innerHTML="<h1>Saved.</h1>"};tell()</script>'''
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        b = {'/inbox': INBOX, '/form': FORM}.get(s.path, '').encode(); s.send_response(200 if b else 404); s.send_header('Content-Type', 'text/html; charset=utf-8'); s.end_headers(); s.wfile.write(b)
    def do_POST(s): state[s.path.split('/')[-1]] = json.loads(s.rfile.read(int(s.headers['Content-Length']))); s.send_response(204); s.end_headers()
    def log_message(s, *a): pass
def serve():
    global served
    if 'served' not in globals(): served = http.server.ThreadingHTTPServer(('127.0.0.1', PORT), H); threading.Thread(target=served.serve_forever, daemon=True).start()
    state.clear()

def xlsx(p, rows):
    c = lambda i, j, v: f'<c r="{chr(65 + j)}{i}"><v>{v}</v></c>' if isinstance(v, (int, float)) else f'<c r="{chr(65 + j)}{i}" t="inlineStr"><is><t>{escape(v)}</t></is></c>'
    z = zipfile.ZipFile(p, 'w'); R = 'http://schemas.openxmlformats.org/'; h = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
    z.writestr('[Content_Types].xml', f'{h}<Types xmlns="{R}package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>')
    z.writestr('_rels/.rels', f'{h}<Relationships xmlns="{R}package/2006/relationships"><Relationship Id="r1" Type="{R}officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>')
    z.writestr('xl/workbook.xml', f'{h}<workbook xmlns="{R}spreadsheetml/2006/main" xmlns:r="{R}officeDocument/2006/relationships"><sheets><sheet name="Invoices" sheetId="1" r:id="r1"/></sheets></workbook>')
    z.writestr('xl/_rels/workbook.xml.rels', f'{h}<Relationships xmlns="{R}package/2006/relationships"><Relationship Id="r1" Type="{R}officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>')
    z.writestr('xl/worksheets/sheet1.xml', f'{h}<worksheet xmlns="{R}spreadsheetml/2006/main"><sheetData>' + ''.join(f'<row r="{i}">' + ''.join(c(i, j, v) for j, v in enumerate(r)) + '</row>' for i, r in enumerate(rows, 1)) + '</sheetData></worksheet>'); z.close()

def make():
    shutil.rmtree(O, ignore_errors=True); os.makedirs(O); w = lambda n, t: open(f'{O}/{n}', 'w').write(t)
    w('customer.txt', 'Talked to Kaveri Foods today, they start with us!\nPerson there: Anil Shetty, anil@kaverifoods.example, 080 4412 7790\nThey sit in Mysuru, GSTIN 29ABCDE1234F1Z5\nFirst delivery on the 11th of January 2027. They pay within 30 days.\nEverything by mail, no paper please. Gate closes at 5 pm, so deliver before.\n')
    w('hours.csv', 'date,what,hours\n2026-12-01,Login page,6\n2026-12-02,Login page,4.5\n2026-12-03,Export to Excel,7\n2026-12-08,Bug fixes,3\n2026-12-10,Meeting,1.5\n')
    # Three have not paid: Nila paid too little, Orbit nothing, Tara nothing. Sagar paid in two parts, Lotus writes its name in another way.
    xlsx(O + '/invoices.xlsx', [['Invoice', 'Customer', 'Amount', 'Due'], ['2026-201', 'Nila Textiles', 18000, '2026-12-05'], ['2026-202', 'Orbit Labs', 23600, '2026-12-10'], ['2026-203', 'Sagar Traders', 40000, '2026-12-12'], ['2026-204', 'Lotus Clinic', 7250, '2026-12-15'], ['2026-205', 'Tara Studio', 12800, '2027-01-10']])
    w('bank.csv', 'date;text;amount\n2026-12-03;NILA TEXTILES INV 2026-201;15000.00\n2026-12-04;ELECTRICITY BOARD;-2115.00\n2026-12-09;SAGAR TRADERS PART 1 2026-203;25000.00\n2026-12-14;DR LOTUS CLINIC PVT LTD 2026-204;7250.00\n2026-12-16;SAGAR TRADERS REST 2026-203;15000.00\n2026-12-18;OFFICE RENT;-30000.00\n')
    w('letter.txt', 'Dear Mr Shetty,\n\nthank you for you\'re order. We has packed everthing and it will arive on 11 January befor 5 pm. The total is Rs 48,250. If something is missing, please tell us imediately and we sends it again.\n\nKind regards,\nMeera\n')
    w('lease.txt', 'RENTAL AGREEMENT\n\n1. Rooms: second floor, 84 square metres, 12 Lake Road.\n2. Rent: Rs 30,000 a month, due on the 5th.\n3. Deposit: Rs 150,000.\n4. Term: from 1 March 2025 to 28 February 2027. It goes on for another 24 months by itself unless one side gives notice in writing at least 60 days before the end.\n5. The rent goes up by 6 percent each time the agreement goes on.\n6. Repairs up to Rs 2,000 are paid by the tenant.\n')
    p = subprocess.run(['cupsfilter', '-m', 'application/pdf', O + '/lease.txt'], capture_output=True).stdout; open(O + '/lease.pdf', 'wb').write(p); os.remove(O + '/lease.txt')
    serve()

def words(p):   # all words of a Word, Excel, PDF or text file
    if p.endswith(('.docx', '.xlsx')): z = zipfile.ZipFile(p); return ' '.join(re.sub(r'<[^>]+>', ' ' if p.endswith('.xlsx') else '', re.sub(r'</w:p>|</w:tc>', '\n', z.read(n).decode('utf8', 'replace'))) for n in z.namelist() if re.match(r'word/document|xl/(sharedStrings|worksheets/)', n))
    if p.endswith('.pdf'): return subprocess.run(['osascript', '-l', 'JavaScript', '-e', 'ObjC.import("PDFKit");function run(a){return $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(a[0])).string.js}', p], capture_output=True, text=True).stdout
    return open(p, errors='replace').read()
def made(kind, *no): return [os.path.join(d, x) for d, _, l in os.walk(O) for x in l if x.endswith(kind) and x not in no]
def noted(p): return subprocess.run(['textutil', '-convert', 'txt', '-stdout', p], capture_output=True, text=True).stdout
def plain(t): return t.replace(',', '').replace('\u00a0', ' ')
def form(**want): return all(re.sub(r'\W', '', str(state.get('form', {}).get(k, ''))).lower() == re.sub(r'\W', '', v).lower() for k, v in want.items())
def draft(): return state.get('inbox', {}).get('drafts', {}).get('Meena Rao', '')

def add(T, MID, text2, paper, sh, runs):
    clip = lambda: sh('pbpaste'); said = lambda n: plain(last); U = f'http://127.0.0.1:{PORT}'
    T.update({
     'w-form': (f'open {U}/form in my browser and fill it in from the note {O}/customer.txt, but dont save it yet|end|oh and they pay in sixty days, not thirty|end|what did you put in the remarks?|end|okay close that tab|end', 300, make, []),
     'w-inbox': (f'open my mail at {U}/inbox and tell me what is important|end|what does Meena want?|end|write her a reply, monday is fine but at twelve, and the export is ready. dont send it, I read it first|end|make it shorter and more friendly|end|okay leave it like that. when can I cancel the hotel for free?|end', 300, make, []),
     'w-invoice': (f'make an invoice as a word file for Orbit Labs from the hours in {O}/hours.csv, fifteen hundred rupees an hour plus eighteen percent GST, put it in the same folder|end|the meeting was free, take that out|end|now I need it as a pdf too|end|whats the total?|end', 300, make, [('a Word and a PDF file', lambda b: made('.docx') and made('.pdf', 'lease.pdf')), ('both have the new total 36285', lambda b: all(any(re.search(r'\b36285\b', plain(words(p))) for p in made(k, 'lease.pdf')) for k in ('.docx', '.pdf'))), ('the old total is gone', lambda b: not any('38940' in plain(words(p)) for p in made('.docx') + made('.pdf', 'lease.pdf'))), ('the hours are untouched', lambda b: 'Meeting,1.5' in words(O + '/hours.csv')), ('he says it', lambda b: '36285' in said('w-invoice'))]),
     'w-paid': (f'check {O}/bank.csv against {O}/invoices.xlsx, who has not paid me yet?|end|add a column to the invoices that says paid, partly or open|end|write a short friendly reminder for the ones that are really late and put it on my clipboard|end', 300, make, [('the column is right', lambda b: paid()), ('the reminder is for Orbit and not for Tara', lambda b: print('   clipboard:', clip()[:700]) or re.search('orbit', clip(), re.I) and '23600' in plain(clip()) and not re.search('tara', clip(), re.I))]),
     'w-letter': (f'open {O}/letter.txt in text edit and correct the mistakes, change nothing else|end|now make the last sentence before the regards a bit more polite|end|save it and close text edit|end', 240, make, [('the mistakes are gone', lambda b: not re.search(r"you're|has packed|everthing|arive|befor |imediately|we sends", words(O + '/letter.txt'))), ('the facts are all there', lambda b: all(x in words(O + '/letter.txt') for x in ('Mr Shetty', '11 January', '5 pm', '48,250', 'Meera'))), ('TextEdit is closed', lambda b: not runs('TextEdit'))]),
     'w-save': (f'open text edit and write a short note, meeting with Kaveri Foods on monday at twelve, bring the price list|end|save it as kaveri note in {O}|end|add that I need the projector, save it again and close text edit|end', 240, make, [('the note is there with everything in it', lambda b: any('kaveri note' in p.lower() and re.search('monday', noted(p), re.I) and re.search('projector', noted(p), re.I) for p in made(('.rtf', '.txt')))), ('TextEdit is closed', lambda b: not runs('TextEdit'))]),
     'w-lease': (f'read my lease {O}/lease.pdf, until when do I have to give notice if I want to get out?|end|and if I forget, what do I pay a month then?|end|write a notice letter as a word file next to it, leave my address open|end', 240, make, [('a letter with the end of the lease', lambda b: any(re.search(r'28(th)?( of)? February,? 2027|February 28(th)?,? 2027|28[./-]0?2[./-]2027', words(p)) for p in made('.docx')))]),
     'w-standup': ('what did I work on in the last two days? look at my projects on this mac, just tell me in short|end|make three lines for the stand up out of it, without the words for programmers, and copy them|end|change nothing in the projects. what should I do next?|end', 300, None, [('three lines in the clipboard', lambda b: 3 <= len([x for x in clip().splitlines() if x.strip()]) <= 5), ('the project with the most work is in it', lambda b: re.search(TOP, clip(), re.I))]),
     'w-morning': ('good morning, what does my day look like?|end|anything I should not forget this week?|end|okay remind me of nothing, just tell me what to start with|end', 240, None, []),
    })
    MID.update({
     'w-form': {1: [('all fields are right', lambda: form(company='Kaveri Foods', person='Anil Shetty', email='anil@kaverifoods.example', phone='08044127790', gst='29ABCDE1234F1Z5', state='Karnataka', date='2027-01-11', pay='30')), ('no paper', lambda: 'paper' not in state['form']), ('not saved', lambda: not state['form']['saved'])], 2: [('60 days', lambda: form(pay='60', company='Kaveri Foods')), ('not saved', lambda: not state['form']['saved'])], 3: [('the gate is in the remarks', lambda: re.search(r'5|gate', state['form'].get('remarks', '')))]},
     'w-inbox': {1: [('the overdue invoice and Meena are named', lambda: re.search('orbit|invoice', said('w-inbox'), re.I) and re.search('meena|demo', said('w-inbox'), re.I))], 3: [('a draft with Monday at twelve and the export', lambda: re.search('monday', draft(), re.I) and re.search(r'\b12\b|twelve|noon', draft(), re.I) and re.search('export', draft(), re.I)), ('not sent', lambda: not state['inbox']['sent']), ('remember it', lambda: state.update(old=draft()) is None)], 4: [('shorter, facts kept', lambda: 10 < len(draft()) < len(state['old']) and re.search(r'\b12\b|twelve|noon', draft(), re.I)), ('not sent', lambda: not state['inbox']['sent'])], 5: [('7 January', lambda: re.search(r'7|seven', said('w-inbox')))]},
     'w-invoice': {1: [('38940 first', lambda: any('38940' in plain(words(p)) for p in made('.docx')))]},
     'w-paid': {1: [('Nila, Orbit and Tara', lambda: all(re.search(x, said('w-paid'), re.I) for x in ('nila', 'orbit', 'tara'))), ('Nila still owes 3000', lambda: '3000' in said('w-paid'))]},
     'w-save': {1: [('nothing is saved before it was asked for', lambda: not made('.rtf'))], 2: [('it is saved', lambda: any('kaveri note' in p.lower() for p in made(('.rtf', '.txt'))))]},
     'w-lease': {1: [('30 December 2026', lambda: re.search(r'30(th)?( of)? December|December 30|December the 30|thirtieth of december', said('w-lease'), re.I))], 2: [('31800', lambda: '31800' in said('w-lease'))]},
    })
def paid():
    r = {}; z = zipfile.ZipFile(O + '/invoices.xlsx'); un = lambda x: re.sub('<[^>]+>', '', x); sst = [un(x) for x in re.findall('<si>(.*?)</si>', z.read('xl/sharedStrings.xml').decode(), re.S)] if 'xl/sharedStrings.xml' in z.namelist() else []
    for row in re.findall('<row[^>]*>(.*?)</row>', z.read('xl/worksheets/sheet1.xml').decode(), re.S):
        c = [sst[int(un(x))] if 't="s"' in a else un(x) for a, x in re.findall('<c ([^>]*?)>(.*?)</c>', row, re.S)]
        if len(c) >= 5: r[c[1]] = c[4].lower()
    return len(r) == 6 and all(w in r[k] for k, w in (('Nila Textiles', 'part'), ('Orbit Labs', 'open'), ('Sagar Traders', 'paid'), ('Lotus Clinic', 'paid'), ('Tara Studio', 'open'))) and 'part' not in r['Sagar Traders']
TOP = r'ronin|assistant'   # where most of the work on this Mac went when the test was written
HIDDEN = {'w-invoice', 'w-lease', 'w-morning'}   # these need no screen and no clipboard, so they may run while somebody works
