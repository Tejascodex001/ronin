"use client";
import { useEffect, useState } from "react";
import { money } from "../lib/money";

const saved = () => (typeof window === "undefined" ? [] : JSON.parse(localStorage.getItem("basket") ?? "[]"));

export default function Shop({ first }) {
  const [list, setList] = useState(first);
  const [words, setWords] = useState("");
  const [basket, setBasket] = useState(saved());
  const [message, setMessage] = useState("");

  useEffect(() => {
    if (!words) return;
    fetch("/api/search?q=" + words)
      .then((r) => r.json())
      .then(setList);
  }, [words]);

  useEffect(() => {
    localStorage.setItem("basket", JSON.stringify(basket));
  }, []);

  function add(tea) {
    const old = basket.find((b) => b.id === tea.id);
    // A moment for the button animation.
    setTimeout(() => {
      if (old) { old.quantity++; setBasket(basket); }
      else setBasket([...basket, { id: tea.id, name: tea.name, price: tea.price, quantity: 1 }]);
    }, 100);
  }

  async function order() {
    const r = await fetch("/api/orders", { method: "POST", body: JSON.stringify({ items: basket }) });
    const j = await r.json();
    setMessage("Ordered for " + money(j.total));
    setBasket([]);
  }

  const count = basket.length;
  const sum = basket.reduce((s, b) => s + b.price, 0);
  return (
    <>
      <input aria-label="Search" value={words} onChange={(e) => setWords(e.target.value)} />
      <ul>
        {list.map((t, i) => (
          <li key={i}>
            <a href={"/product/" + t.id}>{t.name}</a> {money(t.price)} <span>{t.stock} left</span>{" "}
            <button onClick={() => add(t)}>Add {t.name}</button>
          </li>
        ))}
      </ul>
      <p id="basket">Basket: {count} things, {money(sum)}</p>
      <button onClick={order}>Order</button>
      <p role="status">{message}</p>
    </>
  );
}
