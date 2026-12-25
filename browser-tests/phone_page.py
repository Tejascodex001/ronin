from playwright.sync_api import expect
from helpers import code, connect, job, tell

NOT_TESTED = {
    'Speak': 'only in the Android app; tried in an emulator',
    'link "https://example.com/a"': 'a link in an answer, it leads out of this computer; that it is a safe link is checked',
    'link "Open in the Ronin app"': 'needs the Android app; tried in an emulator',
}


def newest(page):
    """The last job in the chat; the ones before it are from other checks"""
    return page.locator('article').last


ASK = ['run_command', {'command': 'echo tidy; sleep 1', 'seconds': 20}]


def check_connect_with_the_code(page, t):
    """Opening the link from the QR code and pressing Connect opens the chat"""
    c = code()
    page.goto('/#' + c)
    expect(page.get_by_label('Code')).to_have_value(c)
    expect(page.get_by_role('link', name='Open in the Ronin app')).to_be_visible(visible=t.size == 'phone')
    assert '#' not in page.url, 'the code is still in the address bar'
    t.shot('connect')
    page.get_by_label('Name of this phone').fill('Phone of a check')
    page.get_by_role('button', name='Connect').click()
    expect(page.get_by_role('status')).to_have_text('Ready')
    expect(page.get_by_role('heading', name='Connect this phone')).to_be_hidden()
    page.reload()
    expect(page.get_by_role('status')).to_have_text('Ready')


def check_wrong_code(page, t):
    """A wrong code says so and lets nobody in"""
    code()
    page.goto('/')
    page.get_by_label('Code').fill('AAAA-BBBB-CCCC')
    page.get_by_role('button', name='Connect').click()
    expect(page.get_by_role('alert')).to_contain_text("isn't right")
    expect(page.get_by_label('Tell Ronin what to do')).to_be_hidden()
    t.allow('403')


def check_get_the_app(page, t):
    """An Android phone can fetch the app from the page; a computer isn't offered it"""
    page.goto('/')
    link = page.get_by_role('link', name='Get the Android app first')
    if t.size == 'computer':
        expect(link).to_be_hidden()
        return
    with page.expect_download() as d:
        link.click()
    with open(d.value.path(), 'rb') as f:
        assert f.read(2) == b'PK'


def check_a_job_with_yes(page, t):
    """A job asks first, runs after Yes, and its answer is shown with bold, code and links"""
    connect(page)
    job(page, 'Tidy up', [ASK, 'All **tidy**. I ran `echo tidy`, see https://example.com/a\n\n```\n<b>raw</b>\n```'])
    expect(page.get_by_role('heading', name='Run this command?')).to_be_visible()
    t.shot('question')
    page.get_by_role('button', name='Yes').click()
    expect(newest(page).locator('b', has_text='tidy')).to_be_visible()
    expect(newest(page).locator('pre', has_text='<b>raw</b>')).to_be_visible()
    expect(newest(page).get_by_role('link', name='https://example.com/a')).to_have_attribute('rel', 'noopener noreferrer')
    expect(page.get_by_label('Tell Ronin what to do')).to_have_value('')


def check_a_job_with_no(page, t):
    """No keeps the command from running"""
    connect(page)
    job(page, 'Tidy up', [ASK, 'Then I leave it.'])
    page.get_by_role('button', name='No', exact=True).click()
    expect(newest(page).get_by_text('Then I leave it.', exact=True)).to_be_visible()


def check_stop(page, t):
    """Stop ends a job, and the page says it was stopped"""
    connect(page)
    job(page, 'Wait', [ASK, 'never said'])
    expect(page.get_by_role('heading', name='Run this command?')).to_be_visible()
    page.get_by_role('button', name='Stop').click()
    expect(newest(page).get_by_text('Stopped.', exact=True)).to_be_visible()
    expect(page.get_by_role('heading', name='Run this command?')).to_be_hidden()
    expect(page.get_by_role('button', name='Stop')).to_be_hidden()


def check_long_answer(page, t):
    """A very long word and a long answer stay inside the page, and the end is in view"""
    connect(page)
    job(page, 'Write a lot', ['x' * 600 + '\n\n' + '\n\n'.join(f'Line {i} of a long answer.' for i in range(60)) + '\n\nThe end.'])
    expect(newest(page).get_by_text('The end.', exact=True)).to_be_in_viewport()
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), 'the page is wider than the screen'


def check_two_phones(page, t):
    """What one phone asks is seen on the other, and either may answer"""
    connect(page)
    other = t.another()
    connect(other, alone=False)
    job(page, 'Together', [ASK, 'Both see this.'])
    other.get_by_role('button', name='Yes').click()
    expect(newest(page).get_by_text('Both see this.', exact=True)).to_be_visible()
    expect(newest(other).get_by_text('Both see this.', exact=True)).to_be_visible()


def check_removed_on_the_mac(page, t):
    """A phone removed on the Mac goes back to connecting and says why"""
    connect(page)
    tell('forget', 'FORGOT')
    expect(page.get_by_text('This phone was removed on the Mac')).to_be_visible()
    t.allow('401')


def check_mac_gone_and_back(page, t):
    """When the Mac goes away the page says so and can't send; when it is back it connects by itself"""
    connect(page)
    tell('off', 'OFF')
    expect(page.get_by_text('Not connected. Trying again…')).to_be_visible()
    expect(page.get_by_role('button', name='Send')).to_be_disabled()
    t.shot('gone')
    tell('on', 'ON')
    expect(page.get_by_role('status')).to_have_text('Ready', timeout=20000)
    t.allow('/events')


def check_choose_from_a_list(page, t):
    """When more than one thing fits, the phone shows the list; one can be picked, or none"""
    connect(page)
    box = page.get_by_label('Tell Ronin what to do')
    box.fill('open madeup')
    box.press('Enter')
    expect(page.get_by_role('heading', name='Which one?')).to_be_visible()
    t.shot('list')
    page.get_by_role('button', name='Cancel').click()
    expect(page.get_by_role('heading', name='Which one?')).to_be_hidden()
    expect(newest(page).get_by_text('All right, nothing opened.')).to_be_visible()
    box.fill('open madeup')
    box.press('Enter')
    name = 'Madeup Studio' if t.size == 'phone' else 'Madeup Player'
    page.get_by_role('button', name=name).click()
    expect(page.get_by_role('heading', name='Which one?')).to_be_hidden()
    expect(newest(page).get_by_text(f'Opening {name}', exact=True)).to_be_visible()
