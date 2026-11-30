/**
 * The lexer and its tokens, over whichever engine runs them: the native
 * addon in Node, WebAssembly in a browser.
 */

import type { Matcher, PatternMatcher } from "./describe.js";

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
  /** Three numbers a place: the start, the end and the stop of its value. */
  extents(
    value: string,
    text: string,
    starts: Uint32Array,
    flags: Uint8Array,
  ): Uint32Array;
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

/** A place a value starts at. */
export interface Place {
  /** Index of its first character in the text: where a token starts. */
  start: number;
  /** True when the character before it may open the value: a quote, a bracket, the `>` of a tag. */
  opened?: boolean;
  /** True when the value is the whole of a field: where it also ends its line, a value that keeps its marks keeps those at its end. */
  field?: boolean;
}

/** Where a value is in a text. */
export interface Extent {
  /** Index of its first character: the place asked about, or one sign before or after it. */
  start: number;
  /** Index just past its last character. */
  end: number;
  /** Where the reading stopped: the start of the token that ended the value, or the end of the text. */
  stop: number;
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
     * The extents of the values of `text` that start at `places`, each
     * a value of the form `form`: where it starts, where it ends, and
     * where the reading stopped. The text is read as this lexer's
     * tokens, from each place on, in the engine.
     */
    extents(text: string, form: ValueForm, places: readonly Place[]): Extent[] {
      const starts = Uint32Array.from(places, (place) => place.start);
      const flags = Uint8Array.from(
        places,
        (place) => (place.opened ? 1 : 0) | (place.field ? 2 : 0),
      );
      const found = this.#engine.extents(
        JSON.stringify(form),
        text,
        starts,
        flags,
      );
      return places.map((_, at) => ({
        start: found[3 * at],
        end: found[3 * at + 1],
        stop: found[3 * at + 2],
      }));
    }
  };
}
