#!/usr/bin/env python3
"""Tries write_document without a brain: a Word file and a PDF from text, changes in a file that Word itself could have made (words cut into pieces, curly quotes, a header), a table row taken out.
   app/bench/paper/run.py <test build>      The files stay in ~/Documents/Ronin Test/paper to be looked at."""
import json, os, re, shutil, subprocess, sys, zipfile
exe = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); D = os.path.expanduser('~/Documents/Ronin Test/paper'); shutil.rmtree(D, ignore_errors=True); os.makedirs(D); good = bad = 0
def do(**a): return subprocess.run([exe, '--quiet', '--yes', '--cut', '9000', '--tool', 'write_document', json.dumps(a)], capture_output=True, text=True, timeout=60).stdout.split('write_document ->', 1)[-1].strip()
def ok(what, x, more=''):
    global good, bad
    if x: good += 1
    else: bad += 1; print('WRONG:', what, '|', str(more)[:700])
def xml(p, n='word/document.xml'): return zipfile.ZipFile(p).read(n).decode()
T = '''# Invoice 2026-131

>> 26 December 2026

**To:** Orbit Labs
12 Lake Road, Mysuru

| Date | Work | Hours | Amount |
|---|---|---|---|
| 1 Dec | Login page & fixes <new> | 10.5 | Rs 15,750 |
| 3 Dec | Export to Excel | 7 | Rs 10,500 |
| Subtotal | | | Rs 26,250 |
| GST 18% | | | Rs 4,725 |
| Total | | | Rs 30,975 |

## How to pay

- Within **14 days**
- By bank transfer to [your account]

1. First step
2. Second step

Kind regards,
Tejas'''
r = do(path=D + '/invoice.docx', text=T, pdf=True); ok('saved, one page, both', '1 page.' in r and 'invoice.pdf' in r, r); ok('read back whole', all(x in r for x in ('Rs 30,975', 'fixes <new>', '14 days', '[your account]', 'Tejas')) and '**' not in r.split('READ BACK')[1], r)
x = xml(D + '/invoice.docx'); subprocess.run(['xmllint', '--noout', '-'], input=x.encode(), check=True); ok('a real table and heading', x.count('<w:tr>') == 6 and 'w:val="Heading1"' in x); ok('amounts on the right', re.search(r'<w:jc w:val="right"/></w:pPr>(?:(?!</w:p>).)*Rs 30,975', x))
r = do(path=D + '/invoice.docx', changes=[dict(old='Rs 30,975', new='Rs 30,000'), dict(old='Export to Excel', whole=True)]); ok('changed', r.startswith('Saved') and 'Rs 30,000' in r and 'Export' not in r and 'OLD text' in r, r); ok('one row less', xml(D + '/invoice.docx').count('<w:tr>') == 5)
r = do(path=D + '/invoice.pdf', **{'from': D + '/invoice.docx'}); ok('PDF from the Word file', 'Rs 30,000' in r and '30,975' not in r, r)
# A file like Word makes it.
w = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'; src = D + '/contract.docx'; shutil.copy(D + '/invoice.docx', src); z = zipfile.ZipFile(D + '/invoice.docx'); o = zipfile.ZipFile(src, 'w')
body = '<w:p w:rsidR="1"><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="C00000"/></w:rPr><w:t>The tenant’s rent is Rs 30,</w:t></w:r><w:proofErr w:type="spellStart"/><w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve">000 a month </w:t></w:r><w:r><w:t>from 1 March.</w:t></w:r></w:p><w:p><w:r><w:t>Notice: 60 days &amp; in writing.</w:t></w:r></w:p>'
for i in z.infolist(): o.writestr(i, re.sub(r'<w:body>.*?(?=<w:sectPr)', lambda m: '<w:body>' + body, z.read(i).decode(), flags=re.S) if i.filename == 'word/document.xml' else z.read(i))
o.writestr('word/header1.xml', f'<?xml version="1.0"?><w:hdr {w}><w:p><w:r><w:t>Contract with Orbit</w:t></w:r></w:p></w:hdr>'); o.close()
r = do(path=src, changes=[dict(old="tenant's rent is Rs 30,000", new='tenant’s rent is Rs 31,800'), dict(old='60 days & in', new='90 days & in'), dict(old='Orbit', new='Tara')]); x = xml(src)
ok('words in pieces', r.startswith('Saved') and '31,800 a month from 1 March' in r and '90 days & in writing' in r, r); ok('looks stay', 'C00000' in x and '<w:i/>' in x and 'w:val="center"' in x and 'proofErr' in x, x); ok('header too', 'Contract with Tara' in xml(src, 'word/header1.xml')); subprocess.run(['xmllint', '--noout', '-'], input=x.encode(), check=True)
was = open(src, 'rb').read(); r = do(path=src, changes=[dict(old='90 days', new='30 days'), dict(old='never there', new='x')]); ok('all or nothing', 'Nothing was changed' in r and open(src, 'rb').read() == was, r)
open(D + '/invoice.docx', 'ab').write(b''); os.utime(D + '/invoice.docx', (1, 1)); r = do(path=D + '/invoice.docx', text='# New'); ok('work of others is kept', r.startswith('Nothing was done'), r)
r = do(path=D + '/long.pdf', text='# Long\n' + '\n'.join(f'## Part {i}\n' + 'Some words that fill the page. ' * 40 for i in range(12))); ok('several pages', int((re.search(r'(\d+) pages', r) or [0, 0])[1]) >= 3, r[:300])
ok('wrong ending', do(path=D + '/a.odt', text='x').startswith('Nothing')); ok('two ways at once', do(path=D + '/a.docx', text='x', **{'from': D + '/invoice.docx'}).startswith('Nothing'))
subprocess.run(['qlmanage', '-t', '-s', '1100', '-o', D, D + '/invoice.docx'], capture_output=True, timeout=30)
print(f'{good} good, {bad} wrong')
