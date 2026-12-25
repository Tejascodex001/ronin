import { find } from "../../../lib/store";
import { money } from "../../../lib/money";

export default async function Product({ params }) {
  const tea = find(params.id);
  if (!tea) return <p>Not found</p>;
  return (
    <main>
      <h1>{tea.name}</h1>
      <p>{money(tea.price)}</p>
      <p>{tea.stock} left</p>
    </main>
  );
}
