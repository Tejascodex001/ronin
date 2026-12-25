import { notFound } from "next/navigation";
import { find } from "../../../lib/store";
import { money } from "../../../lib/money";

export default async function Product({ params }) {
  const tea = find(Number((await params).id));
  if (!tea) notFound();
  return (
    <main>
      <h1>{tea.name}</h1>
      <p>{money(tea.price)}</p>
      <p>{tea.stock} left</p>
    </main>
  );
}
