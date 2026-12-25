# Tea shop

`npm run build && npm start`, or `npm run dev`.

- `/` lists the teas with price and what is left in stock, always as it is now. The search box filters while you type and always shows what fits the words in the box.
- `/product/<id>` shows one tea. An id that doesn't exist gives a 404 page.
- "Add" puts a tea into the basket, one more with every click however quick. The basket survives a reload. It shows the number of things and the sum.
- "Order" sends the basket to `POST /api/orders` as `{"items": [{"id": 1, "quantity": 2}]}`. The answer is `{"total": <sum>}`, worked out on the server from its own prices. Less in stock than ordered: status 409 and nothing changes. Something that isn't a valid order, such as a quantity that isn't a whole number above 0: status 400. After an order the basket is empty and the list shows the new stock.
- Prices are kept in paise and shown like ₹1,250.50. The browser console stays free of errors.
