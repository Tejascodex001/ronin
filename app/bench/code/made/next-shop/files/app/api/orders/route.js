import { find } from "../../../lib/store";

export async function POST(request) {
  const { items } = await request.json();
  let total = 0;
  for (const i of items) {
    const tea = find(i.id);
    if (tea.stock < i.quantity) return Response.json({ error: "Not enough " + tea.name }, { status: 409 });
    tea.stock -= i.quantity;
    total += (i.price ?? tea.price) * i.quantity;
  }
  return Response.json({ total });
}
