const PRODUCTS = {
  mug: { name: "Mug", price: 350 },
  notebook: { name: "Notebook", price: 120 },
  pen: { name: "Pen", price: 45 },
};

const cart = {}; // product id -> quantity

function add(id) {
  cart[id] = (cart[id] || 0) + 1;
  show();
}

function total() {
  let sum = 0;
  for (const id of Object.keys(cart)) {
    sum += PRODUCTS[id].price;
  }
  if (sum >= 1000) {
    sum = sum - sum * 0.01;
  }
  return Math.round(sum);
}

function show() {
  const list = document.getElementById("cart");
  list.innerHTML = "";
  for (const [id, quantity] of Object.entries(cart)) {
    const item = document.createElement("li");
    item.textContent = `${quantity} x ${PRODUCTS[id].name}`;
    list.append(item);
  }
  document.getElementById("total").textContent = total();
}

document.querySelectorAll("button[data-id]").forEach((button) => {
  button.addEventListener("click", () => add(button.dataset.id));
});

document.getElementById("clear").addEventListener("click", () => {
  for (const id of Object.keys(cart)) delete cart[id];
  show();
});

document.getElementById("news").addEventListener("submit", (event) => {
  event.preventDefault();
  const email = document.getElementById("email").value.trim();
  const message = document.getElementById("news-message");
  if (email.includes("@")) {
    message.textContent = "Please enter a valid email address.";
    return;
  }
  message.textContent = "Thank you, you are on the list!";
});
