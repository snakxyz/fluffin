// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { expect, test } from "vitest";
import { promise, readWish } from "../../src/lib/remind";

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

test.each([
  ["Recuérdame llamar a mamá a las 6", ["Llamar a mamá", 10, 18, 0, "never"]],
  ["Recuérdame mañana por la mañana comprar leche", ["Comprar leche", 11, 9, 0, "never"]],
  ["recuérdame en media hora sacar la pizza", ["Sacar la pizza", 10, 14, 50, "never"]],
  ["Recuérdame a las 6 y media que salga", ["Salga", 10, 18, 30, "never"]],
  ["Rappelle-moi demain à 9h30 d'appeler Zoé", ["Appeler Zoé", 11, 9, 30, "never"]],
  ["Rappelle-moi dans 20 minutes de sortir le pain", ["Sortir le pain", 10, 14, 40, "never"]],
  ["Rappelle-moi tous les jours à 8 heures de prendre mes pilules", ["Prendre mes pilules", 11, 8, 0, "daily"]],
  ["Erinnere mich um 18 Uhr daran, Mama anzurufen", ["Mama anzurufen", 10, 18, 0, "never"]],
  ["Erinnere mich morgen früh an den Zahnarzt", ["Den Zahnarzt", 11, 9, 0, "never"]],
  ["Erinnere mich um halb sieben an das Essen", ["Das Essen", 10, 18, 30, "never"]],
  ["Ricordami tra un'ora di stirare", ["Stirare", 10, 15, 20, "never"]],
  ["Ricordami ogni lunedì alle 10 di annaffiare le piante", ["Annaffiare le piante", 15, 10, 0, "weekly"]],
  ["Lembra-me amanhã às 9 de ligar ao João", ["Ligar ao João", 11, 9, 0, "never"]],
  ["Me lembre na sexta-feira às 17h de enviar o relatório", ["Enviar o relatório", 12, 17, 0, "never"]],
  ["Θύμισέ μου στις 6 να πάρω τη μαμά", ["Να πάρω τη μαμά", 10, 18, 0, "never"]],
  ["θυμισε μου αυριο το πρωι να παρω γαλα", ["Να παρω γαλα", 11, 9, 0, "never"]],
  ["Θύμισέ μου σε μισή ώρα να βγάλω το φαγητό", ["Να βγάλω το φαγητό", 10, 14, 50, "never"]],
  ["Θύμισέ μου κάθε μέρα στις 8 το πρωί να πάρω τα χάπια", ["Να πάρω τα χάπια", 11, 8, 0, "daily"]],
  ["Θύμισέ μου στις 9 και μισή το βράδυ να κλειδώσω", ["Να κλειδώσω", 10, 21, 30, "never"]],
])("%s", (said, want) => expect(at(said)).toEqual(want));

test("without \"remind me\", as the reminders window reads it", () => {
  const open = (s: string) => { const w = readWish(s, now, true); return w && [w.text, w.at.getDate(), w.at.getHours(), w.lang]; };
  expect(open("at 6 call mom")).toEqual(["Call mom", 10, 18, "en"]);
  expect(open("στις 6 κάλεσε τη Μαρία")).toEqual(["Κάλεσε τη Μαρία", 10, 18, "el"]);
  expect(open("call mom")).toBeNull();
});

test.each(["Recuérdame cómo funciona esto", "Rappelle-moi pourquoi", "Erinnere mich, wie das geht", "Θύμισέ μου πώς γίνεται"])("not a reminder: %s", (said) => expect(at(said)).toBeNull());
test("the promise is in the same language", () => {
  const tomorrow = new Date(Date.now() + 864e5);
  expect(promise(tomorrow, "never", "el")).toMatch(/^Θα σου το θυμίσω αύριο στις /);
  expect(promise(tomorrow, "daily", "de")).toMatch(/^Ich erinnere dich morgen um .*, jeden Tag$/);
});
