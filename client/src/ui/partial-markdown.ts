/**
 * Closes the markdown a streaming reply has opened but not yet closed, so it renders as what it will be rather than as
 * raw markers: `**bold wo` shows bold while the word is still arriving, an open fence shows as code, and a link whose
 * address is still arriving shows as its text (docs/spec/streaming.md). Applied to the draft only; the stored reply
 * renders as written.
 */
export function closeOpenMarkdown(text: string): string {
  const fence = openFence(text);
  if (fence) return `${text}${text.endsWith("\n") ? "" : "\n"}${fence}`;
  // Inline markup does not cross a blank line, so only the last paragraph can hold an open one.
  const paragraphStart = text.lastIndexOf("\n\n") + 1;
  return text.slice(0, paragraphStart) + closeInline(text.slice(paragraphStart));
}

/** The fence to close with, when the text ends inside a fenced code block. */
function openFence(text: string): string | undefined {
  let open: string | undefined;
  for (const line of text.split("\n")) {
    const marker = /^ {0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (!marker) continue;
    if (open === undefined) open = marker;
    else if (marker[0] === open[0] && marker.length >= open.length && line.trim() === marker) open = undefined;
  }
  return open;
}

type Delimiter = { marker: string; at: number };

function closeInline(paragraph: string): string {
  // A link whose address is still arriving shows as its text; so does a bracket still waiting for its `]`.
  let text = paragraph.replace(/\[([^\]]*)\]\([^)]*$/, "$1").replace(/\[([^\]]*)$/, "$1");
  const open: Delimiter[] = [];
  let code: Delimiter | undefined;
  let i = 0;
  while (i < text.length) {
    const char = text[i]!;
    if (char === "\\") {
      i += 2;
      continue;
    }
    if (char === "`") {
      const run = runAt(text, i, "`");
      if (!code) code = { marker: run, at: i };
      else if (run === code.marker) code = undefined;
      i += run.length;
      continue;
    }
    if (code || (char !== "*" && char !== "_" && char !== "~")) {
      i++;
      continue;
    }
    const run = runAt(text, i, char);
    i += run.length;
    if (char === "~" && run.length !== 2) continue;
    const before = text[i - run.length - 1];
    const after = text[i];
    // An underscore inside a word (snake_case) is not emphasis.
    if (char === "_" && isWordChar(before) && isWordChar(after)) continue;
    // A bullet: a marker at the start of a line followed by a space.
    if (char !== "~" && after === " " && /(^|\n)[ \t]*$/.test(text.slice(0, i - run.length))) continue;
    for (const marker of split(run)) {
      const top = open.at(-1);
      if (top?.marker === marker && before !== undefined && !/\s/.test(before)) open.pop();
      else if (after === undefined || !/\s/.test(after)) open.push({ marker, at: i - run.length });
    }
  }
  if (code) return `${text}${code.marker}`;
  if (open.length === 0) return text;
  // An opener with nothing after it yet is dropped rather than closed: `****` would render as literal asterisks.
  while (open.length > 0 && text.slice(open.at(-1)!.at).replace(/^[*_~]+/, "").trim() === "") {
    text = text.slice(0, open.pop()!.at);
  }
  // A closer after a space is not a closer, so trailing space goes first.
  return text.trimEnd() + open.reverse().map((delimiter) => delimiter.marker).join("");
}

function runAt(text: string, from: number, char: string): string {
  let end = from;
  while (text[end] === char) end++;
  return text.slice(from, end);
}

// `***` opens both strong and emphasis.
function split(run: string): string[] {
  if (run[0] === "~") return [run];
  if (run.length >= 3) return [run.slice(0, 2), run.slice(0, 1)];
  return [run];
}

function isWordChar(char: string | undefined): boolean {
  return char !== undefined && /[\p{L}\p{N}]/u.test(char);
}
