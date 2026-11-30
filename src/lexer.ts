/**
 * The lexer and its tokens, over whichever engine runs them: the native
 * addon in Node, WebAssembly in a browser.
 */

import {
  type Class,
  type Matcher,
  type PatternMatcher,
  partsOf,
} from "./describe.js";

/** A piece of the text and what it is. */
export interface Token {
  /** The kind of the matcher that found the token, or `OTHER`. */
  kind: string;
  /** Index of the token's first character in the text. */
  start: number;
  /** Index just past its last character. */
  end: number;
  /** The token's text: `text.slice(start, end)`. */
  text: string;
}

/** What an engine gives for a text. */
export interface TokenArrays {
  /** For each token, the place of its kind in the engine's kinds. */
  kinds: Uint16Array;
  /** For each token, its end. A token starts where the one before ends. */
  ends: Uint32Array;
}

/** A lexer in the engine. */
export interface EngineLexer {
  kinds(): string[];
  tokens(text: string): TokenArrays;
  /** Four numbers a value: the index of its name, its start, its end, and 1 where it is tied. */
  named(walk: string, text: string, own: Uint32Array): Uint32Array;
}

/**
 * What differs from one kind of value to another in where it ends. A
 * value runs to the next white space, or to what closes the quote,
 * bracket or tag it stands right after, without the signs after it that
 * end a sentence or a number.
 */
export interface ValueForm {
  /** Signs the value ends before, where one is a token: `<`, `?`. */
  ends?: string;
  /** True when it goes on over one space between two digits: `123 45 6789`. */
  spaced?: boolean;
  /** What a second part is, after one space and a capital or a digit: the `AB` of `1012 AB`. The token after the space is the whole of it. */
  secondPart?: PatternMatcher;
  /** True for a value of any signs, as a password is: a sign that opens and is not closed is its first, and where it fills a field it keeps the signs at its end. */
  keepsMarks?: boolean;
}

/**
 * A walk from a name to the value that stands after it. The names are
 * tokens of a kind you chose, and the walk knows no word of any
 * language: the words that tie a value to its name are given to it.
 *
 * A value is tied to its name by a sign (`:`, `=`, `>`), by a quote or a
 * bracket, by one of `ties`, or by one of `verbs` a few words on. Or it
 * only stands after its name. Markup between the two is passed over.
 */
export interface NamedForm {
  /** The kind of the tokens that are names. */
  name: string;
  /** The kind of tokens that are names too, and name nothing: words that lead to a value, as `your` does. */
  lead?: string;
  /** Kinds of token that are words, beside `WORD`. */
  words?: string[];
  /** Where a value ends. */
  value?: ValueForm;
  /** A value follows its name within this many tokens that are no white space. */
  reach: number;
  /** Words that tie a value to its name, in lower case: `is`, `of`. */
  ties?: string[];
  /** Verbs that tie a value to a name a few words back, in lower case: `the PIN for this card is 4821`. */
  verbs?: string[];
  /** How many words may stand between a name and such a verb. */
  between?: number;
  /** Words that only say the value is a number, and are a part of the name: `number`. */
  numbers?: string[];
  /** Words that are passed over where the second of the pair, which ties, follows: `["such", "as"]`. */
  pairs?: [first: string, second: string][];
  /** For a value that stands one space after its name and nowhere else: what it starts with. */
  starts?: Class;
  /** True for names that count only as words of a sentence: after a space or at the start of a line, with a small letter in them. */
  inProse?: boolean;
}

/** A value found after a name. */
export interface NamedValue {
  /** The index of the name's token. */
  name: number;
  /** Index of the value's first character in the text, and just past its last. A value may be empty or a word: what it has to be is yours to say. */
  start: number;
  end: number;
  /** True when a sign, a quote, a word or a verb ties the value to its name, and false when it only stands after it. */
  tied: boolean;
}

/**
 * The tokens of one text. They cover it: every character belongs to
 * exactly one token.
 *
 * The tokens are kept as two arrays of numbers, and a `Token` object is
 * made when one is asked for. To go through a long text without making an
 * object for every token, use `kind`, `start`, `end` and `text` with an
 * index.
 */
export class Tokens implements Iterable<Token> {
  readonly #text: string;
  readonly #kindNames: readonly string[];
  readonly #kinds: Uint16Array;
  readonly #ends: Uint32Array;

  constructor(text: string, kindNames: readonly string[], arrays: TokenArrays) {
    this.#text = text;
    this.#kindNames = kindNames;
    this.#kinds = arrays.kinds;
    this.#ends = arrays.ends;
  }

  /** How many tokens there are. */
  get length(): number {
    return this.#kinds.length;
  }

  /** The kind of token `index`. */
  kind(index: number): string {
    return this.#kindNames[this.#kinds[index]];
  }

  /** Where token `index` starts in the text. */
  start(index: number): number {
    return index === 0 ? 0 : this.#ends[index - 1];
  }

  /** Where token `index` ends in the text. */
  end(index: number): number {
    return this.#ends[index];
  }

  /** The text of token `index`. */
  text(index: number): string {
    return this.#text.slice(this.start(index), this.#ends[index]);
  }

  /** Token `index`, or `undefined` outside the tokens. */
  at(index: number): Token | undefined {
    if (!Number.isInteger(index) || index < 0 || index >= this.length) {
      return undefined;
    }
    return {
      kind: this.kind(index),
      start: this.start(index),
      end: this.end(index),
      text: this.text(index),
    };
  }

  /**
   * The indexes of the tokens of the given kinds, in the order of the
   * text. It reads the kinds as numbers: on a long text it is the way
   * to find the few tokens a rule is about.
   */
  indexesOf(...kinds: string[]): number[] {
    const wanted = new Uint8Array(this.#kindNames.length);
    for (const kind of kinds) {
      const place = this.#kindNames.indexOf(kind);
      if (place >= 0) wanted[place] = 1;
    }
    const found: number[] = [];
    const all = this.#kinds;
    for (let index = 0; index < all.length; index++) {
      if (wanted[all[index]] === 1) found.push(index);
    }
    return found;
  }

  /** The tokens of the given kinds, in the order of the text. */
  ofKind(...kinds: string[]): Token[] {
    return this.indexesOf(...kinds).map((index) => this.at(index) as Token);
  }

  *[Symbol.iterator](): Iterator<Token> {
    for (let index = 0; index < this.length; index++) {
      yield this.at(index) as Token;
    }
  }
}

/** A matcher of the catalog: its kind, its group and what it matches. */
export interface CatalogEntry {
  kind: string;
  group: string;
  summary: string;
}

/**
 * More matchers to add to the built-in ones: network addresses, secrets,
 * payment details, personal numbers, identifiers and the smaller forms of
 * written text. They are given in the order they are to be tried, the
 * more specific first.
 */
export interface Catalog {
  /** Every matcher of the catalog and what it matches. */
  entries(): readonly CatalogEntry[];
  /** Every matcher of the catalog. */
  all(): Matcher[];
  /** The matchers of the groups named: `network`, `secrets`, `finance`, `personal`, `technical`, `text`. */
  group(...groups: string[]): Matcher[];
  /** The matchers of the kinds named, in the order of the catalog. */
  of(...kinds: string[]): Matcher[];
}

/** The catalog of an engine, which gives it as JSON. */
export function catalogOver(read: () => string): Catalog {
  let entries: readonly CatalogEntry[] | undefined;
  const all = () => {
    entries ??= Object.freeze(JSON.parse(read()) as CatalogEntry[]);
    return entries;
  };
  const pick = (wanted: (entry: CatalogEntry) => boolean): Matcher[] =>
    all()
      .filter(wanted)
      .map((entry) => ({ catalog: entry.kind }));
  const known = (names: string[], of: (entry: CatalogEntry) => string) => {
    const missing = names.find(
      (name) => !all().some((entry) => of(entry) === name),
    );
    if (missing !== undefined) {
      throw new Error(`the catalog has no ${JSON.stringify(missing)}`);
    }
  };
  return {
    entries: all,
    all: () => pick(() => true),
    group(...groups) {
      known(groups, (entry) => entry.group);
      return pick((entry) => groups.includes(entry.group));
    },
    of(...kinds) {
      known(kinds, (entry) => entry.kind);
      return pick((entry) => kinds.includes(entry.kind));
    },
  };
}

/** Each walk as the engine is told of it: a walk is described once. */
const described = new WeakMap<NamedForm, string>();
function describe(form: NamedForm): string {
  let walk = described.get(form);
  if (walk === undefined) {
    walk = JSON.stringify({
      ...form,
      ...(form.starts && { starts: partsOf(form.starts) }),
    });
    described.set(form, walk);
  }
  return walk;
}

/** The `Lexer` class over an engine that builds lexers. */
export function lexerOver(create: (matchers: string) => EngineLexer) {
  /**
   * Splits text into tokens: words, numbers, dates, times, email
   * addresses, URLs, amounts of money, and the kinds of the matchers it is
   * given, which are tried before the built-in ones in the order given.
   *
   * Build a lexer once and use it for every text.
   */
  return class Lexer {
    readonly #engine: EngineLexer;

    /** The kinds a token can have, in the order their matchers are tried. */
    readonly kinds: readonly string[];

    constructor(matchers: readonly Matcher[] = []) {
      this.#engine = create(JSON.stringify(matchers));
      this.kinds = Object.freeze(this.#engine.kinds());
    }

    /** The tokens of `text`, from start to end. */
    tokens(text: string): Tokens {
      return new Tokens(text, this.kinds, this.#engine.tokens(text));
    }

    /**
     * The values of `text` after the names `own`: indexes of its tokens,
     * in their order, as `tokens(text).indexesOf` gives them. Several
     * walks may share a lexer, and each is given the names that are its
     * own: the name of another walk is a word to it. A name inside the
     * value before it names nothing. The engine keeps the tokens of the
     * text it lexed last, so the walks over one text lex it once.
     */
    named(text: string, form: NamedForm, own: readonly number[]): NamedValue[] {
      const found = this.#engine.named(
        describe(form),
        text,
        Uint32Array.from(own),
      );
      const values: NamedValue[] = [];
      for (let at = 0; at < found.length; at += 4) {
        values.push({
          name: found[at],
          start: found[at + 1],
          end: found[at + 2],
          tied: found[at + 3] === 1,
        });
      }
      return values;
    }
  };
}
