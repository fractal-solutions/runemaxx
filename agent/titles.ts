/**
 * Turn a first user prompt into a short session title that fits the sidebar.
 * Kept pure so the protocol smoke test can assert it without starting the agent.
 */

const LEADING_FILLER = /^(?:(?:please|kindly|hey|ok|okay|now|then|so|just|simply|can you|could you|would you|will you|i want you to|i want|i need you to|i'd like you to|help me|let's|lets|we need to|the)\s+)+/i;
const CLAUSE = /\s+(?:and|then|so|but|because|where|which|while|after|before|using|via|with|to|for)\s+/i;
const SKIP = new Set([
  'a', 'an', 'some', 'that', 'this', 'it', 'its', 'of', 'for', 'to', 'the',
  'in', 'on', 'at', 'by', 'from', 'into', 'over', 'under', 'about',
  'is', 'are', 'was', 'were', 'be', 'being',
]);

/** Short, word-boundary title from the sensible first clause of a prompt. */
export function sessionTitle(input: string): string {
  let text = input
    .replace(/[\r\n]+/g, ' ')
    .replace(/\s+/g, ' ')
    .replace(/^[>\-*#\d.\s]+/, '')
    .replace(/[`*_~]/g, '')
    .trim();

  text = text.replace(LEADING_FILLER, '');
  const clause = CLAUSE.exec(text);
  if (clause && clause.index > 0) text = text.slice(0, clause.index);
  text = text.replace(/[.!?;:,]+$/, '').trim();

  const words = text.split(/\s+/).filter(Boolean)
    .filter(word => !SKIP.has(word.toLowerCase()));
  if (!words.length) return 'New task';

  let title = words[0]!;
  for (const word of words.slice(1)) {
    const next = `${title} ${word}`;
    if (next.length > 26) break;
    title = next;
  }
  title = title.charAt(0).toUpperCase() + title.slice(1);
  return title.length > 28 ? `${title.slice(0, 27)}…` : title;
}
