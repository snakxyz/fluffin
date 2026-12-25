import type { Feeling } from "./face";

/** Words that colour a sentence. Checked in order; the first group that matches decides. */
const WORDS: [Feeling, RegExp][] = [
  ["love", /\b(love you|love it|adore|hugs?|sweet of you|thank you so much|cute)\b|❤|🥰|😍|💛/i],
  ["sad", /\b(sad|sorry to hear|unfortunately|passed away|heartbreaking|lonely|miss (you|them|him|her)|grief|condolences|regret)\b|😢|😭|💔/i],
  ["worried", /\b(careful|warning|danger(ous)?|risky?|error|failed|sorry|can(no|')t|unable|emergency|be aware)\b|⚠|😟/i],
  ["surprised", /\b(wow|whoa|incredible|unbelievable|surpris(e|ing|ingly)|no way|amazingly)\b|😮|😲/i],
  ["excited", /\b(awesome|amazing|fantastic|congratulations|congrats|hooray|yay|let's go|can't wait|woohoo)\b|🎉|🥳|🚀|!!/i],
  ["proud", /\b(well done|great job|nailed it|you did it|perfect(ly)?|solved)\b|💪|🏆/i],
  ["happy", /\b(glad|happy|great|nice|good (news|morning|evening)|hello|hi there|welcome|fun|enjoy|haha|you're welcome)\b|😊|😄|🙂|!$/i],
  ["thinking", /\b(hmm|let me think|perhaps|maybe|it depends|consider)\b|🤔/i],
];
/** Reads the mood of a piece of text. It follows words and punctuation; it is a way of acting, not of feeling. */
export function feel(text: string): Feeling {
  const t = text.trim();
  for (const [f, re] of WORDS) if (re.test(t)) return f;
  return /\?\s*$/.test(t) ? "curious" : "calm";
}
/** How the voice changes with it. */
export const PACE: Partial<Record<Feeling, number>> = { excited: 1.07, happy: 1.03, sad: 0.92, love: 0.96, thinking: 0.96, sleepy: 0.88 };
