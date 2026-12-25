import unittest
from datetime import date

from library import due_date, fine, late_days, renew


class LibraryTest(unittest.TestCase):
    def test_due_after_two_weeks(self):
        self.assertEqual(due_date(date(2026, 3, 2)), date(2026, 3, 16))

    def test_due_on_sunday_moves_to_monday(self):
        self.assertEqual(due_date(date(2026, 3, 1)), date(2026, 3, 16))

    def test_sundays_do_not_count(self):
        self.assertEqual(late_days(date(2026, 3, 13), date(2026, 3, 17)), 3)

    def test_three_late_days_are_free(self):
        self.assertEqual(fine(date(2026, 3, 9), date(2026, 3, 12)), 0)

    def test_four_late_days(self):
        self.assertEqual(fine(date(2026, 3, 9), date(2026, 3, 13)), 8)

    def test_renew(self):
        new = renew({"due": date(2026, 3, 16), "renewals": 0}, date(2026, 3, 10))
        self.assertEqual(new, {"due": date(2026, 3, 24), "renewals": 1})


if __name__ == "__main__":
    unittest.main()
