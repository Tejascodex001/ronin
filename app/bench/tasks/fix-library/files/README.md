# Library loans

`library.py` works out when a book is due and what a late return costs.

- The library is closed on Sundays and on the holidays passed in as a set of dates.
- `due_date(borrowed, holidays)`: a loan lasts 14 days. If that day is a closed day, the
  book is due on the next day the library is open.
- `late_days(due, returned, holidays)`: the number of days after the due date up to and
  including the day of return, not counting closed days. Never less than 0.
- `fine(due, returned, holidays, child=False)`: whole rupees.
  - Up to 3 late days cost nothing. From the 4th late day on, every late day costs 2 rupees,
    the first three included.
  - A fine is never more than 50 rupees.
  - Children pay half of what an adult would pay for the same return, rounded down.
- `renew(loan, today, holidays)`: `loan` is a dict with `due` (a date) and `renewals` (a number).
  Returns a new dict with the new due date, worked out as if the book was borrowed today, and one
  more renewal. The dict passed in is not changed.
  A book can be renewed twice at most, and not when it is already late (today is after the due
  date). In both cases `renew` raises `ValueError`.
