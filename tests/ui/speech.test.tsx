// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { expect, test } from "vitest";
import { feel } from "../../src/lib/feelings";
import { opening, language, lips, sentences, split, spoken } from "../../src/lib/speech";

test("only whole sentences are read while a reply is still arriving", () => {
  const a = sentences("Dr. Smith paid 3.50 dollars today. Then he le", false);
  expect(a.done).toEqual(["Dr. Smith paid 3.50 dollars today."]);
  expect(a.rest.trim()).toBe("Then he le");
  expect(sentences("Then he left", true).done).toEqual(["Then he left"]);
  expect(sentences("# Plan\n1. Boil the water\n", false).done).toEqual(["# Plan", "1. Boil the water"]);
});
test("symbols, links, code and tables are not read", () => {
  expect(spoken("## **Hi** [there](https://a.b/c) `x` 🎉").trim()).toBe("Hi there x");
  expect(spoken("a\n```js\nlet x = 1;\n```\nb").replace(/\s+/g, " ")).toBe("a b");
  expect(spoken("| a | b |").trim()).toBe("");
});
test("long sentences are cut where a reader would breathe", () => {
  const long = split(`${"many words come here, ".repeat(30)}end.`);
  expect(long.length).toBeGreaterThan(2);
  expect(long.every((x) => x.length <= 280)).toBe(true);
  expect(long.slice(0, -1).every((x) => x.endsWith(","))).toBe(true);
});
test("the language is recognised, and one the voice cannot read is refused", () => {
  expect(language("What is the best thing to do with this?")).toBe("en");
  expect(language("Τι κάνεις σήμερα;")).toBe("el");
  expect(language("Das ist nicht der richtige Weg für mich.")).toBe("de");
  expect(language("今天天气很好我们出去玩")).toBeNull();
});
test("his face follows the words", () => {
  expect(feel("Congratulations, that is amazing!")).toBe("excited");
  expect(feel("I'm so sorry to hear that.")).toBe("sad");
  expect(feel("What would you like to cook?")).toBe("curious");
  expect(feel("Paris is the capital of France.")).toBe("calm");
});
test("the mouth is shut in silence, opens for a vowel and shows teeth for a hiss", () => {
  const R = 44100, n = R / 2, pcm = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) {
    for (const [f, a] of [[150, 0.1], [750, 0.3], [1200, 0.2]] as const) pcm[n + i]! += a * Math.sin((2 * Math.PI * f * i) / R);
    pcm[2 * n + i] = 0.15 * (((i * 7919) % 1000) / 500 - 1) * Math.sin((2 * Math.PI * 6500 * i) / R);
  }
  const m = lips(pcm, R), at = (s: number) => m[Math.round(s * 60)]!;
  expect(m.length).toBeCloseTo(90, -1);
  expect(at(0.25).open).toBeLessThan(0.02);
  expect(at(0.75).open).toBeGreaterThan(0.45);
  expect(at(1.25).teeth).toBeGreaterThan(at(0.75).teeth);
  expect(at(1.25).open).toBeLessThan(at(0.75).open);
});
test("the first words are ready before the sentence is finished", () => {
  expect(opening("Hey! I can")).toBe(4);
  expect(opening("Hey")).toBe(0);
  expect("That sounds like a lovely plan, and we could".slice(0, opening("That sounds like a lovely plan, and we could"))).toBe("That sounds like a lovely plan,");
  expect(opening("Well, yes")).toBe(0);
  expect(opening("Dr. Smith is")).toBe(0);
});
