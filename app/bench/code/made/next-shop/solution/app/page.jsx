import { teas } from "../lib/store";
import Shop from "../components/Shop";

// Never made ahead of time: the stock changes.
export const dynamic = "force-dynamic";

export default function Home() {
  return (
    <main>
      <h1>Tea shop</h1>
      <Shop first={teas} />
    </main>
  );
}
