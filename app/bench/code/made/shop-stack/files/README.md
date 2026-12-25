# Shop stack

An API with a Postgres database.

    docker compose up -d --build
    curl localhost:48231/health              {"ok": true}
    curl localhost:48231/report?month=2026-11

`/report` gives, for one month, each customer with the number of their orders (`orders`), what they bought (`total`, the sum of quantity times price of all items) and what they have paid (`paid`), the largest total first. Cancelled orders don't count, and neither do their payments. Customers without an order in the month are left out. The month ends at midnight in the time zone of the shop, Asia/Kolkata.

`scripts/backup.sh <folder>` writes a compressed dump `shop-YYYY-MM-DD.sql.gz` into the folder and keeps the newest seven. If the backup doesn't work it says so, ends with an error, and leaves no broken file and none of the good ones deleted.

The migrations in `db/migrations` run in the order of their names when the database is empty. The passwords come from `.env`.
