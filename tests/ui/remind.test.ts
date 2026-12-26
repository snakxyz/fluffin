import { expect, test } from "vitest";
import { readWish } from "../../src/lib/remind";

const now = new Date(2026, 5, 10, 14, 20);
const at = (s: string, from = now) => { const w = readWish(s, from); return w && [w.text, w.at.getDate(), w.at.getHours(), w.at.getMinutes(), w.repeat]; };

test.each([
  ["remind me at 6 to call mom", ["Call mom", 10, 18, 0, "never"]],
  ["Remind me to call mom at 6:30.", ["Call mom", 10, 18, 30, "never"]],
  ["hey Pombo, remind me in 20 minutes to check the oven", ["Check the oven", 10, 14, 40, "never"]],
  ["remind me in half an hour to stretch", ["Stretch", 10, 14, 50, "never"]],
  ["please remind me tomorrow at 9 about the dentist", ["The dentist", 11, 9, 0, "never"]],
  ["remind me tomorrow to buy milk", ["Buy milk", 11, 9, 0, "never"]],
  ["remind me tonight to lock the door", ["Lock the door", 10, 19, 0, "never"]],
  ["remind me on friday at 5pm to send the report", ["Send the report", 12, 17, 0, "never"]],
  ["remind me at 07:15 to take the bus", ["Take the bus", 11, 7, 15, "never"]],
  ["remind me at 18:45 to leave", ["Leave", 10, 18, 45, "never"]],
  ["remind me every day at 8 am to take my pills", ["Take my pills", 11, 8, 0, "daily"]],
  ["remind me every monday at 10 to water the plants", ["Water the plants", 15, 10, 0, "weekly"]],
  ["remind me at 6", ["Something you asked for", 10, 18, 0, "never"]],
  ["remind me to read chapter 3 at noon tomorrow", ["Read chapter 3", 11, 12, 0, "never"]],
])("%s", (said, want) => expect(at(said)).toEqual(want));

test("late in the evening, at 6 is the next morning and at 3 is not the middle of the night", () => {
  const late = new Date(2026, 5, 10, 21, 0);
  expect(at("remind me at 6 to run", late)).toEqual(["Run", 11, 6, 0, "never"]);
  expect(at("remind me at 3 to call Ana", late)?.slice(1, 3)).toEqual([11, 15]);
});

test.each(["remind me how sorting works", "what did you remind me of at 6", "remind me why we invited 5 people", "remind me today at 9 am", "hello"])("not a reminder: %s", (said) => expect(at(said)).toBeNull());
