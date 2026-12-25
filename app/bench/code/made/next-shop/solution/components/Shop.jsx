"use client";
import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { money } from "../lib/money";

const saved = () => { try { return JSON.parse(localStorage.getItem("basket")) ?? []; } catch { return []; } };

export default function Shop({ first }) {
  const router = useRouter();
  const [found, setFound] = useState(null);
  const list = found ? first.filter((t) => found.includes(t.id)) : first;
  const [words, setWords] = useState("");
  const [basket, setBasket] = useState(null);
  const [message, setMessage] = useState("");

  useEffect(() => {
    if (!words.trim()) return setFound(null);
    const stop = new AbortController();
    fetch("/api/search?q=" + encodeURIComponent(words), { signal: stop.signal })
      .then((r) => r.json())
      .then((l) => setFound(l.map((t) => t.id)))
      .catch(() => {});
    return () => stop.abort();
  }, [words]);

  useEffect(() => {
    setBasket(saved());
  }, []);
  useEffect(() => {
    if (basket) localStorage.setItem("basket", JSON.stringify(basket));
  }, [basket]);

  function add(tea) {
    setBasket((b) => (b ?? []).some((x) => x.id === tea.id) ? b.map((x) => (x.id === tea.id ? { ...x, quantity: x.quantity + 1 } : x)) : [...(b ?? []), { id: tea.id, name: tea.name, price: tea.price, quantity: 1 }]);
  }

  async function order() {
    const r = await fetch("/api/orders", { method: "POST", body: JSON.stringify({ items: basket.map(({ id, quantity }) => ({ id, quantity })) }) });
    const j = await r.json();
    if (!r.ok) return setMessage(j.error);
    setMessage("Ordered for " + money(j.total));
    setBasket([]);
    router.refresh();
  }

  const count = (basket ?? []).reduce((s, b) => s + b.quantity, 0);
  const sum = (basket ?? []).reduce((s, b) => s + b.price * b.quantity, 0);
  return (
    <>
      <input aria-label="Search" value={words} onChange={(e) => setWords(e.target.value)} />
      <ul>
        {list.map((t) => (
          <li key={t.id}>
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
