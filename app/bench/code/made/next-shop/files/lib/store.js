// Kept in memory: a real shop would have a database here.
const g = globalThis;
g.teas ??= [
  { id: 1, name: "Assam", price: 25010, stock: 10 },
  { id: 2, name: "Darjeeling", price: 125050, stock: 3 },
  { id: 3, name: "Nilgiri", price: 18020, stock: 7 },
  { id: 4, name: "Dooars", price: 9990, stock: 0 },
];
export const teas = g.teas;
export const find = (id) => teas.find((t) => t.id === id);
