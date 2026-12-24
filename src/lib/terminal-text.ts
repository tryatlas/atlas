/**
 * A command's output as a reader sees it in a terminal, for showing it
 * outside one.
 *
 * Commands an agent runs in a PTY (`terminal/create`) print colour and cursor
 * escapes, and progress bars redraw a line with `\r`. Shown verbatim they read
 * as `[32m✓[0m`, with every redraw of a progress bar stacked on one line.
 * This drops the escapes and applies the carriage returns. Display only: the
 * agent is always given the bytes as they were.
 */

// CSI (`ESC [ … final`), OSC (`ESC ] … BEL` or `ESC ] … ESC \`), and the
// two-byte escapes (`ESC c`, `ESC =`, …). Built from code points rather than
// written as a literal: the control bytes are the point here.
const ESC = String.fromCharCode(0x1b);
const BEL = String.fromCharCode(0x07);
const ESCAPES = new RegExp(
  [
    `${ESC}\\[[0-?]*[ -/]*[@-~]`,
    `${ESC}\\][^${BEL}${ESC}]*(?:${BEL}|${ESC}\\\\)`,
    `${ESC}[@-Z\\\\-_]`,
  ].join("|"),
  "g",
);

// Erase to the end of the line (`ESC [ K`, `ESC [ 0K`): a progress bar sends it
// after `\r` so that a shorter redraw leaves nothing of the longer one behind.
const ERASE_TO_END = `${ESC}[K`;
const ERASE_TO_END_CODE = new RegExp(`^${ESC}\\[0?K$`);
const LINE_EDITS = new RegExp(`(\r|${ESC}\\[K)`);

/** `text` without terminal escapes, with each `\r` overwriting its line from
 *  the start and each erase-to-end-of-line clearing the rest of it, the way a
 *  terminal draws it. */
export function plainTerminalText(text: string): string {
  if (!text.includes("\x1b") && !text.includes("\r")) return text;
  const bare = text.replace(ESCAPES, (code) => (ERASE_TO_END_CODE.test(code) ? ERASE_TO_END : ""));
  return bare
    .split("\n")
    .map((line) => {
      // "\r\n" ends a line; it does not overwrite it.
      const body = line.endsWith("\r") ? line.slice(0, -1) : line;
      if (!body.includes("\r") && !body.includes(ERASE_TO_END)) return body;
      let drawn = "";
      let column = 0;
      for (const part of body.split(LINE_EDITS)) {
        if (part === "\r") {
          column = 0;
        } else if (part === ERASE_TO_END) {
          drawn = drawn.slice(0, column);
        } else {
          drawn = drawn.slice(0, column) + part + drawn.slice(column + part.length);
          column += part.length;
        }
      }
      return drawn;
    })
    .join("\n");
}
