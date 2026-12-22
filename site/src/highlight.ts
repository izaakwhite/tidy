export type Language = "tsx" | "css";

type Token = "plain" | "keyword" | "control" | "function" | "component" | "tag" | "name" | "string" | "number" | "selector" | "bracket";

type Grammar = [Token, RegExp][];

const grammars: Record<Language, Grammar> = {
  tsx: [
    ["string", /"[^"]*"/y],
    ["plain", /(?<=[^=]>)[^<>{}]+(?=<)/y],
    ["bracket", /<\/?|\/?>/y],
    ["component", /(?<=<\/?)[A-Z]\w*/y],
    ["tag", /(?<=<\/?)[a-z]\w*/y],
    ["control", /\b(?:export|return)\b/y],
    ["keyword", /\bfunction\b/y],
    ["function", /\w+(?=\()/y],
    ["name", /[A-Za-z_]\w*/y],
  ],
  css: [
    ["selector", /\.[\w-]+/y],
    ["name", /[\w-]+(?=:)/y],
    ["string", /#[\da-f]+/y],
    ["number", /\d+(?:px|rem|em|%)?/y],
    ["string", /[a-z][\w-]*/y],
  ],
};

const colors: Record<Token, string> = {
  plain: "",
  keyword: "text-code-keyword",
  control: "text-code-control",
  function: "text-code-function",
  component: "text-code-component",
  tag: "text-code-keyword",
  name: "text-code-name",
  string: "text-code-string",
  number: "text-code-number",
  selector: "text-code-selector",
  bracket: "text-code-bracket",
};

export interface Piece {
  text: string;
  color: string;
}

function matchAt(code: string, position: number, grammar: Grammar): { token: Token; text: string } {
  for (const [token, pattern] of grammar) {
    pattern.lastIndex = position;
    const match = pattern.exec(code);
    if (match) return { token, text: match[0] };
  }
  return { token: "plain", text: code.charAt(position) };
}

export function highlight(code: string, language: Language): Piece[] {
  const pieces: Piece[] = [];
  let position = 0;
  while (position < code.length) {
    const { token, text } = matchAt(code, position, grammars[language]);
    const color = colors[token];
    const previous = pieces.at(-1);
    if (previous && previous.color === color) previous.text += text;
    else pieces.push({ text, color });
    position += text.length;
  }
  return pieces;
}
