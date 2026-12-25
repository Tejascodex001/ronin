"""Due dates and fines for the library. The rules are in README.md."""
from datetime import timedelta

LOAN_DAYS = 14
FREE_DAYS = 3
PER_DAY = 2
MOST = 50
RENEWALS = 2


def is_closed(day, holidays):
    return day.weekday() == 6 or day in holidays


def due_date(borrowed, holidays=frozenset()):
    due = borrowed + timedelta(days=LOAN_DAYS)
    if is_closed(due, holidays):
        due += timedelta(days=1)
    return due


def late_days(due, returned, holidays=frozenset()):
    return max(0, (returned - due).days)


def fine(due, returned, holidays=frozenset(), child=False):
    days = late_days(due, returned, holidays)
    if days < FREE_DAYS:
        return 0
    amount = days * PER_DAY
    if child:
        amount = amount // 2
    return min(amount, MOST)


def renew(loan, today, holidays=frozenset()):
    if loan["renewals"] > RENEWALS:
        raise ValueError("already renewed twice")
    loan["due"] = due_date(today, holidays)
    loan["renewals"] += 1
    return loan
