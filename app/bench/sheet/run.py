#!/usr/bin/env python3
"""Making and changing Excel files, on made-up ones. No model, no internet.
   app/bench/sheet/run.py app/build-x          With openpyxl in the Python that runs it, a file with looks, a second sheet and a chart is tried too."""
import json, os, shutil, subprocess, sys, tempfile, zipfile
app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); os.makedirs(os.path.expanduser('~/Ronin Bench'), exist_ok=True); d = tempfile.mkdtemp(prefix='sheet-', dir=os.path.expanduser('~/Ronin Bench')); os.environ['RONIN_TRIAL'] = tempfile.mkdtemp(); good = bad = 0
def ok(what, x, got=''):
    global good, bad; good += bool(x); bad += not x; print(('ok    ' if x else 'FAIL  ') + what + ('' if x else ' | ' + str(got)[-900:]))
def tool(n, **a): return subprocess.run([app, '--quiet', '--yes', '--cut', '6000', '--tool', n, json.dumps(a)], capture_output=True, text=True, timeout=60).stdout.split(n + ' ->', 1)[-1]
def xml(f, p='xl/worksheets/sheet1.xml'): return zipfile.ZipFile(f).read(p).decode()
f = d + '/bills.xlsx'; o = tool('write_sheet', path=f, rows='Bill,Month,Amount\nPower,March,1840\nPower,April,2115\n"Net, fast",April,999\nTotal,,=SUM(C2:C4)')
ok('a new sheet with a worked out total', 'Saved' in o and 'Total\t\t4954' in o and 'Net, fast' in o, o); ok('the formula is in it', '<f>SUM(C2:C4)</f>' in xml(f), xml(f)); ok('a whole zip', zipfile.ZipFile(f).testzip() is None)
o = tool('write_sheet', path=f, cells=[{'cell': 'C3', 'value': '2015'}]); ok('one cell changed, the total follows', '2015' in o and 'Total\t\t4854' in o and '2115' not in o, o)
o = tool('write_sheet', path=f, rows='Water,May,420', at='A6'); ok('a row below', 'Water\tMay\t420' in o and 'Power\tMarch\t1840' in o, o)
o = tool('write_sheet', path=f, cells=[{'cell': 'D1', 'value': 'Share'}, {'cell': 'D2', 'value': '=ROUND(C2/C5*100,1)'}, {'cell': 'D3', 'value': '=IF(C3>1,"x","y")'}]); ok('one it works out, one it leaves to Excel and says so', '37.9' in o and 'D3' in o.split('It holds now')[0], o)
o = tool('write_sheet', path=f, cells=[{'cell': 'C2', 'value': '=C5'}]); ok('a circle ends', 'C2' in o.split('It holds now')[0], o)
o = tool('write_sheet', path=f, cells=[{'cell': 'A9', 'value': '=WEBSERVICE("http://x.y/"&A1)'}]); ok('no formula that reaches outside', 'reach outside' in o, o)
o = tool('write_sheet', path=f, cells=[{'cell': 'A10', 'value': '007'}, {'cell': 'B10', 'value': '<b>&"é ರ'}]); ok('text stays text', '007' in o and '<b>&"é ರ' in o, o)
o = tool('write_sheet', path=f, sheet='Nope', cells=[{'cell': 'A1', 'value': '1'}]); ok('a sheet that is not there', 'no sheet called' in o, o)
o = tool('write_sheet', path=d + '/x.csv', rows='a,b'); ok('only Excel files', '.xlsx' in o, o)
open(d + '/broken.xlsx', 'w').write('no'); o = tool('write_sheet', path=d + '/broken.xlsx', cells=[{'cell': 'A1', 'value': '1'}]); ok('a broken file is left alone', "can't open" in o and open(d + '/broken.xlsx').read() == 'no', o)
o = tool('write_file', path=d + '/y.xlsx', text='a'); ok('write_file points to the right tool', 'write_sheet' in o, o)
try:
    import openpyxl; from openpyxl.chart import BarChart, Reference; from openpyxl.styles import Font, PatternFill
    g = d + '/rich.xlsx'; w = openpyxl.Workbook(); s = w.active; s.title = 'Costs'; t = w.create_sheet('Plan & more')
    for r in (['What', 'Jan', 'Feb'], ['Rent', 100, 110], ['Food', 50, 60], ['Sum', '=SUM(B2:B3)', '=SUM(C2:C3)']): s.append(r)
    s['B2'].font = Font(bold=True, color='FF0000'); s['B2'].fill = PatternFill('solid', fgColor='FFFF00'); s['B2'].number_format = '#,##0.00'; s.merge_cells('A6:C6'); s['A6'] = 'Note'; c = BarChart(); c.add_data(Reference(s, min_col=2, min_row=1, max_row=3), titles_from_data=True); s.add_chart(c, 'E2'); t['B2'] = 'keep me'; w.save(g)
    a = tool('write_sheet', path=g, cells=[{'cell': 'B2', 'value': '250'}]); b = tool('write_sheet', path=g, sheet='plan & more', cells=[{'cell': 'A1', 'value': 'new'}]); w = openpyxl.load_workbook(g); s = w['Costs']; v = openpyxl.load_workbook(g, data_only=True)['Costs']
    ok('a rich file: value, look, merge, chart and the other sheet', s['B2'].value == 250 and s['B2'].font.bold and s['B2'].fill.fgColor.rgb.endswith('FFFF00') and s['B2'].number_format == '#,##0.00' and s['B4'].value == '=SUM(B2:B3)' and v['B4'].value == 300 and v['C4'].value == 170 and 'A6:C6' in [str(x) for x in s.merged_cells.ranges] and any('chart' in n for n in zipfile.ZipFile(g).namelist()) and w['Plan & more']['B2'].value == 'keep me' and w['Plan & more']['A1'].value == 'new', a + b)
    w = openpyxl.load_workbook(f); ok('others can read what he made', w.active['C3'].value == 2015 and w.active['C5'].value == '=SUM(C2:C4)' and w.active['A1'].font.bold)
except ImportError: print('      without openpyxl: the rich file is not tried')
shutil.rmtree(d, ignore_errors=True); print(f'{good} good, {bad} bad'); sys.exit(bad > 0)
