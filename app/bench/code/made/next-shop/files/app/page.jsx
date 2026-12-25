import { teas } from "../lib/store";
import Shop from "../components/Shop";

export default function Home() {
  return (
    <main>
      <h1>Tea shop</h1>
      <Shop first={teas} />
    </main>
  );
}
