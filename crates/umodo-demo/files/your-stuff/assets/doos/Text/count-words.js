// Words, letters and the time it takes to read a text.
const given = JSON.parse(require("fs").readFileSync(0, "utf8") || "{}");
const text = given.text ?? "";
const words = text.split(/\s+/).filter(Boolean).length;

console.log(JSON.stringify({
  words,
  letters: text.replace(/\s/g, "").length,
  minutes: Math.max(1, Math.round(words / (given.speed ?? 230))),
}));
