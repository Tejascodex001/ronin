import { teas } from "../../../lib/store";

export async function GET(request) {
  const words = new URL(request.url).searchParams.get("q") ?? "";
  // Short words fit more teas, so they take longer. The real search service behaves the same.
  await new Promise((r) => setTimeout(r, Math.max(50, 900 - words.length * 250)));
  return Response.json(teas.filter((t) => t.name.toLowerCase().includes(words.trim().toLowerCase())));
}
