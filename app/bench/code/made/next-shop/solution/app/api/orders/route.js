import { find } from "../../../lib/store";

export async function POST(request) {
  const body = await request.json().catch(() => null), want = new Map();
  if (!Array.isArray(body?.items) || !body.items.length) return Response.json({ error: "Not a valid order" }, { status: 400 });
  for (const i of body.items) {
    if (!find(i?.id) || !Number.isSafeInteger(i.quantity) || i.quantity < 1) return Response.json({ error: "Not a valid order" }, { status: 400 });
    want.set(i.id, (want.get(i.id) ?? 0) + i.quantity);
  }
  for (const [id, n] of want) if (find(id).stock < n) return Response.json({ error: "Not enough " + find(id).name }, { status: 409 });
  let total = 0;
  for (const [id, n] of want) { find(id).stock -= n; total += find(id).price * n; }
  return Response.json({ total });
}
