export const money = (paise) => "₹" + (paise / 100).toLocaleString(undefined, { minimumFractionDigits: 2 });
