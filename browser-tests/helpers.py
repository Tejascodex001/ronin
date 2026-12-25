"""What the checks share: talking to the test Ronin that app/bench/remote/page.py began."""
import json, os, re, tempfile, time

AT = 47910
DIR = os.path.join(tempfile.gettempdir(), 'ronin-browser-checks')
PIPE, SAID = DIR + '/pipe', DIR + '/said.log'


def tell(word, back):
    """Gives the test Ronin a word and waits for his answer"""
    start = os.path.getsize(SAID)
    with open(PIPE, 'w') as f:
        f.write(word + '\n')
    for _ in range(200):
        with open(SAID) as f:
            f.seek(start)
            for line in f:
                if line.startswith(back) and line.endswith('\n'):
                    return line.strip()
        time.sleep(.05)
    raise AssertionError(f'Ronin did not answer "{back}"')


def code():
    return tell('code', 'CODE').split()[1]


def connect(page, alone=True):
    """Connects this browser and waits until Ronin is ready for a job"""
    from playwright.sync_api import expect  # here, for page.py starts without it
    if alone:
        tell('forget', 'FORGOT')  # the phones of earlier checks; twelve is the most he takes
    page.goto('/#' + code())
    page.get_by_role('button', name='Connect').click()
    expect(page.get_by_role('status')).to_have_text(re.compile('Ready|Waiting|Thinking|Working'))
    stop = page.get_by_role('button', name='Stop')
    if stop.is_visible():  # an earlier check broke off in the middle of a job
        stop.click()
    expect(page.get_by_role('status')).to_have_text('Ready')


def job(page, words, script):
    """Gives a job, and says in it what the pretend brain does"""
    page.get_by_label('Tell Ronin what to do').fill(f'{words} SCRIPT {json.dumps(script)}')
    page.get_by_role('button', name='Send').click()
