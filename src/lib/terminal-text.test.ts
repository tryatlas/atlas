import { describe, expect, it } from "vitest";
import { plainTerminalText } from "./terminal-text";

describe("plainTerminalText", () => {
  it("drops colour and cursor escapes", () => {
    expect(plainTerminalText("\x1b[32m✓\x1b[0m passed \x1b[1;31mfailed\x1b[m")).toBe(
      "✓ passed failed",
    );
    expect(plainTerminalText("\x1b]0;window title\x07done\x1b[2K\x1b[1G")).toBe("done");
  });

  it("draws a progress bar's redraws as its last state", () => {
    expect(plainTerminalText("Downloading 10%\rDownloading 55%\rDownloading 100%\ndone")).toBe(
      "Downloading 100%\ndone",
    );
    // A shorter redraw leaves the longer one's tail, as a terminal shows it.
    expect(plainTerminalText("12345\rab")).toBe("ab345");
  });

  it("clears the rest of the line on an erase-to-end before a redraw", () => {
    // A progress line redrawn with `\r`, erase to the end, then the new state.
    expect(plainTerminalText("Building [====>    ] 3/10: serde\r\x1b[K   Compiling tokio")).toBe(
      "   Compiling tokio",
    );
    expect(plainTerminalText("fetching 100%\r\x1b[0Kdone\nnext")).toBe("done\nnext");
    // Mid-line, it keeps what is left of the cursor.
    expect(plainTerminalText("abcdef\rab\x1b[Kc")).toBe("abc");
  });

  it("treats CRLF as a line end, not an overwrite", () => {
    expect(plainTerminalText("one\r\ntwo\r\n")).toBe("one\ntwo\n");
  });

  it("leaves plain text alone", () => {
    expect(plainTerminalText("plain\ntext")).toBe("plain\ntext");
  });
});
