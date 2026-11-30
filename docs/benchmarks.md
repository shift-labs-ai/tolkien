# Tokens against labelled text

How tolkien cuts the spans that people labelled in two public datasets, and
what the fuzzer found. Measured on 23 November 2026; reproduce with:

```bash
python3 tools/corpora.py
cd rust
cargo build --release && python3 ../tools/evaluate.py
cargo run --release --example fuzz -- --seconds 60 ../corpus/docs/*.txt
```

## Corpora

| Corpus | What it is | Documents | Labelled spans |
|---|---|---:|---:|
| `ai4privacy-en` | pii-masking-200k, English: synthetic sentences, 56 kinds of personal data | 43,501 | 137,093 |
| `ai4privacy-de` | the same, German | 52,817 | 163,844 |
| `tab` | Text Anonymization Benchmark, dev split: court cases labelled by hand | 127 | 10,078 |
| `wikipedia` | one article in each of 24 languages and scripts | 24 | none |
| `markit` | markit's benchmark documents converted to markdown | 10 | none |
| `code` | this repository's sources | 39 | none |

The ai4privacy text is generated, and it shows: currencies are glued to
amounts (`764,336.48Rufiyaa`), and a "time" can be the bare number `20`. Its
numbers say how a shape is cut, not how often real text holds that shape.
TAB is real prose.

## What the outcomes mean

For each labelled span: **exact** means one token covers exactly the span,
**inside** that one token covers the span and more, **split** that several
tokens cover exactly the span, and **ragged** that a token crosses its start
or its end. Ragged is the bad one: no combination of whole tokens gives the
span back.

## Labels a matcher exists for

Share of spans that are one token of the expected kind. "Before" is the
lexer as it stood before this run (commit `6d06d83`).

| Corpus | Label | Spans | Before | After | What is left |
|---|---|---:|---:|---:|---|
| ai4privacy-en | `EMAIL` | 4,092 | 99.8% | 99.8% | 9 addresses glued to other text in the source |
| ai4privacy-en | `URL` | 2,910 | 98.6% | 99.8% | 39 took a closing bracket before; that is fixed |
| ai4privacy-en | `DATE` | 4,555 | 67.8% | 67.8% | 32% have no year: `20th September`, `1/20` |
| ai4privacy-en | `DOB` | 2,354 | 67.2% | 67.2% | the same |
| ai4privacy-en | `TIME` | 2,883 | 54.3% | 66.0% | `4 PM` is new; the rest are bare numbers (`20`) and words (`quarter to 23`) |
| ai4privacy-en | `AMOUNT` | 3,103 | 20.4% | 14.4% | see below |
| tab | `DATETIME` | 2,864 | 71.6% | 74.6% | no year (`30 January`), no day (`March 2006`), durations (`three months`) |

`AMOUNT` fell because at least 146 of the "before" hits were wrong: `582k`
was read as 582 kina. The label marks the number only, while a `CURRENCY`
token holds the amount and its currency, and more than half of the amounts
carry a magnitude letter (`0.6m`, `998k`) or a currency code in front
(`Rp0.218m`), neither of which tolkien reads.

## Labels made of digits

No built-in matcher is aimed at these; the catalog has matchers for most
of them, scored further down. They count because a detector for card
numbers or IP addresses is built on the tokens. Share that is exactly one
token with the default lexer:

| Label | Spans | Before | After |
|---|---:|---:|---:|
| `IPV4` | 2,720 | 45.8% | 99.6% |
| `CREDITCARDNUMBER` | 2,574 | 56.9% | 99.4% |
| `ACCOUNTNUMBER` | 2,831 | 51.6% | 97.7% |
| `BUILDINGNUMBER` | 2,714 | 54.8% | 98.4% |
| `ZIPCODE` | 2,322 | 49.4% | 98.9% |
| `PHONEIMEI` | 1,875 | 50.5% | 99.6% |
| `CREDITCARDCVV` | 869 | 50.6% | 98.8% |
| `PIN` | 738 | 53.5% | 99.6% |
| `MASKEDNUMBER` | 2,131 | 47.3% | 91.2% |
| `SSN` | 2,045 | 42.9% | 75.7% |
| `PHONENUMBER` | 2,425 | 17.2% | 37.9% |

Two defects accounted for the "before" column. A number kept the full stop
or comma after it (`215.114.180.213.`), which hit every number that ended a
sentence. And a numeric date was any three short numbers, so the first three
parts of `29.28.197.248` were a date and the fourth a number.

What is left: an SSN or a phone number written with spaces is several
tokens (`838 44 5162`, `+390 599-968-1230`), and a masked number glued to a
currency sign or a `#` is part of that token.

## The marks around a number

Measured on 27 November 2026. A matcher added to the lexer starts only
where a token starts, so a number that takes the `=` before it, or a run
of letters and digits that takes the number after its dash, hides the
value that starts there. Two yardsticks, which pull against each other,
decide which marks a token takes: the share of the labels above that are
one token (English), and the share of 181,508 labelled values of thirteen
datasets, those of magpie's benchmark, that start and end where a token
does.

| | 23 November | No mark joins | A dash joins two digits | And letters with digits |
|---|---:|---:|---:|---:|
| Values that start and end at a token's edge | 96.55% (0.1.2) | 99.44% | **99.52%** | 99.48% |
| `ZIPCODE` | 98.9% | 49.5% | **99.4%** | 99.0% |
| `PHONEIMEI` | 99.6% | 0.0% | **99.8%** | 99.6% |
| `SSN` | 75.7% | 50.6% | **76.0%** | 75.8% |
| `PHONENUMBER` | 37.9% | 11.4% | **37.9%** | 37.9% |
| `ACCOUNTNUMBER` | 97.7% | 99.2% | **99.2%** | 99.1% |

The third column is the rule: a number starts at its first digit or its
sign, a dash joins two digits, and a run of letters and digits joins over
no dash. In the last column fourteen German labels fall by half a point
to five points (`CREDITCARDISSUER`, `ZIPCODE`, `PHONEIMEI`), where a
value is glued to the next word with a dash.

What is left of the 878 values that do not start and end at an edge: a
number glued to a value or a word (206), a run of letters and digits
that holds two values (194), an amount of money (131), a link (112), an
email address (93) and a hashtag (63).

### A comma, an email address and an amount

Measured on 27 November 2026, on the same two yardsticks, after the
rule above:

| | Before | After |
|---|---:|---:|
| Values that start and end at a token's edge | 99.52% | 99.58% |
| An email label that is one `LIKE_EMAIL` token, of 83,551 | 96.77% | 98.60% |
| Values that a comma joins to a number beside them, of 588,708 | 245 | 76 |
| `MASKEDNUMBER`, one token | 92.1% | 96.3% |

- **A comma joins a number where it groups**, before exactly three
  digits. Before, it joined wherever three digits at the most stood
  before it, and took the first digit of what followed: the MAC address
  of `Suite 105,3c:91:5b:af:78:29`, the code of `147,83167`. The cost is
  the decimal comma: `12,5` is three tokens. No label fell by 0.3
  points.
- **An email address has letters of any script before its `@`** (1,451
  labels of `jerom.bjönness@protonmail.com`), an apostrophe there (39),
  and one dot or dash between the parts after its first dot, so that it
  does not run on over `...` (60). Left: an address glued to the word
  before it (186), a label with a space in it (113), `-Adresse` after
  the domain (12).
- **An amount of money is written as one.** `192.41.0.18 den` was an
  amount in denars, and `$6205918475934479913` one of dollars. Left: a
  number after `$` that could be an amount (`$9731377336`, 103), and a
  number before a word that is also a currency (`92867 marks`, 232).

Text in other scripts lexes 8% slower for it (434 MB/s from 473 on the
Wikipedia articles): a word there is looked at once more, for the `@`
after it.

## Tokens that claim a kind outside every label

A token of a kind with no label of that kind under it. Some are real (the
datasets do not label everything), so these are upper bounds on false
positives, English and TAB together:

| Kind | Before | After | What is left |
|---|---:|---:|---|
| `DATE` | 2,942 | 47 | `4.1.10` in a browser version; `07-27-75` at the start of a phone number; 11 real dates TAB did not label |
| `TIME` | 173 | 120 | mostly real times the dataset did not label (`5 pm`, `10AM`); the tail of a MAC address |
| `CURRENCY` | 1,549 | 802 | lone symbols (`$`, `£`), which are real; `21 para` |
| `LIKE_EMAIL` | 13 | 13 | all real addresses |
| `LIKE_URL` | 3 | 3 | all real addresses |

Before, `DATE` took version numbers (`2.9.165`, `10_7_2`) and `CURRENCY`
took the start of any string that began with a digit and a letter the
currency list knows in some case (`3L7gwx…`, `0da8`).

## The catalog

The matchers of the catalog, added with `--catalog`, against the labels
they cover in `ai4privacy-en`. Share of spans that are one token of the
expected kind; "default" is the share that is one token of any kind without
the catalog, where such a span is at best a number or an alphanumeric
sequence: the catalog gives it its kind, and makes one token of the
addresses and numbers that were several.

| Label | Spans | One token, default | Expected kind, with the catalog | What is left |
|---|---:|---:|---:|---|
| `IPV4` | 2,720 | 99.6% | 99.7% | |
| `IPV6` | 2,401 | 0% | 99.6% | |
| `MAC` | 1,114 | 0% | 99.8% | |
| `CREDITCARDNUMBER` | 2,574 | 99.4% | 3.0% | the numbers are made up: 71.2% start as no card network's do, and of the others one in ten has the right check digit. 25.4% are a `LIKE_CARD_NUMBER` |
| `IBAN` | 1,973 | 99.9% | 99.9% | |
| `PHONEIMEI` | 1,875 | 99.6% | 99.7% | |
| `NEARBYGPSCOORDINATE` | 1,651 | 0% | 99.9% | |
| `ETHEREUMADDRESS` | 1,624 | 99.7% | 99.7% | |
| `PHONENUMBER` | 2,425 | 37.9% | 91.3% | a space between groups with no leading zero or `+` |
| `BITCOINADDRESS` | 2,403 | 99.5% | 66.0% | the dataset's addresses are up to 36 characters; a real one has at most 35 |
| `SSN` | 2,045 | 75.7% | 43.3% | half are not of the United States form (`756.4511.8112`, eleven digits together), and a tenth start with 9, 666 or 000, which are never assigned |

The row of card numbers was measured on 30 November 2026. While a
`CARD_NUMBER` was any 13 to 19 digits it stood at 99.3%; the prefixes of
the networks and the check digit are what a card number has, and what
this dataset's numbers do not. Its IBANs do: 1,971 of 1,973 pass mod 97.
Its 849 vehicle numbers are each a `VIN`; 35 of them were a `LIKE_IBAN`
while that form stood before `VIN` in the catalog.

The labels a built-in matcher covers are unchanged with the catalog:
`DATE` 67.8%, `TIME` 66.0%, `EMAIL` and `URL` 99.8%.

Labels say what a matcher finds, not what it finds by mistake. For that,
the tokens of every kind of the catalog were read in the court cases,
Wikipedia, the converted documents and this repository, where no label
covers them, and then in the text of the ai4privacy sentences. The first
version was wrong in ten ways, each now a refused example of its entry:

| What was found | Taken for | Now |
|---|---|---|
| ISBNs, `978-3-931911-18-8` and `3-922296-21-1` | a card number, a telephone number | `ISBN` |
| `192.168.1.20` | a telephone number | needs a group of four digits |
| Case numbers, `682/02` | a fraction | no leading zero |
| Issue numbers, `#516` | a colour | three or four digits need a letter |
| `2008 s`, `22 h` | a duration | a unit of one letter stands against its number |
| `:*` and `:\|` in markdown, `=(` in code, `:3` in a ratio | an emoticon | left out |
| `./C.` in `W./C. 6608` | a file path | two characters of a name |
| A column of numbers, `1 22 333 4444 55555` | a card number | the first group has four digits |
| Account numbers, `#53901976` | a colour | eight digits need a letter |
| `./Ms` in `Mr./Ms` | a file path | after `./`, a second slash or a full stop |

What a shape cannot tell apart is still there: a 19-digit number is a
`CARD_NUMBER`, `$HOME` a `CASHTAG`, `2E18` a `SCIENTIFIC_NUMBER`.

The forms themselves were then checked against their sources, which
[catalog.md](catalog.md) lists. That changed fifteen matchers. Two had the
wrong alphabet (an AWS key ID is base32, a bech32 address leaves out four
characters). Nine missed forms that exist: an IPv4 address at the end of
an IPv6 one, a MAC address in three groups, seven Slack prefixes, an
unsigned JWT, a PEM label with a digit, an IMEI with a software version, a
cashtag of six letters or with a class after a full stop, a hyphen inside
a SemVer identifier, and nine URI schemes. Four took forms that do not
exist: a social security number that is never assigned, an offset of
UTC-13, a latitude of 91, a fine-grained GitHub token of 22 characters.

## What the fuzzer found

Nothing, in 22 MB of documents and 5.1 million mutations over three seeds:
no gap in coverage, no token that breaks its kind's rules, no token that
depends on what stands before it, and no text slower than its length
allows. Its checks were tested by planting twelve bugs in the matchers, one
at a time. It reported eleven within five seconds and cut each text down to
a handful of characters (`"a@e.c."`, `"25:00"`, `"2023 8-8"`). It missed
one, a word list that accepted any prefix of a month name; the date check
now holds its own list of months and catches it.

The fuzzer has two more checks since that run, for the faster lexer: the
tokens are those of asking every matcher at every position, and they are
the same when the text is lexed in pieces. Twenty wrong shortcut rules,
planted one at a time, were each caught twice: by the texts of
`shortcuts_and_hints_change_no_token`, and by the fuzzer within eight
seconds.

It now checks three lexers: the default one and the default one with the
whole catalog on every text, and the default one with one group of the
catalog on every mutated text. Five bugs were planted in what only those
lexers run. It reported the three in the lexer within twelve seconds, and
a card number with no bound on its groups by its time. It missed a
telephone number with no bound: the run that shows it, `01 01 01`, is one
a random mutation seldom builds. The fuzzer now builds such runs itself,
from the first characters of every example of the catalog, and reports
that one every time.

A fourth lexer has the catalog with its looser forms giving way to surer
ones, and the reference it is compared with gives way too. A lexer that
gave way only at the first character of a token was planted, and
reported.

The fuzzer also walks: with the words of a text taken for names, two
walks from a name to its value have to give values that lie in the text,
each after its name, in linear time. A cut that stepped back one byte
over a quote of three was planted. Documents and their mutations did not
show it in eight seconds: they seldom put a quote or a tie after a word.
The fuzzer now builds texts of what a walk reads, and reports that
fault at once, cut down to `"s ’"`.

It did not find the defects above, and could not have: every one of them
was a rule doing what it said. They came from comparing the tokens with
what people had labelled.

## Decisions these numbers ask for

Each is a new rule or a new matcher, not a repair. The catalog answers
three of them and leaves the default lexer as it was; the others are open.

| Gap | Size | What it would take |
|---|---|---|
| Dates without a year or a day | 32% of ai4privacy dates, about 9% of TAB's | Accept `30 January`, `20th September`, `March 2006`. fastlex rejected these on purpose. `1/20` cannot be told from a fraction |
| Phone numbers | 62% are several tokens | Answered by the catalog's `PHONE_NUMBER`: 91.3% are one token |
| SSNs with spaces | 23% are three tokens | Answered by the catalog's `US_SSN` for the United States form |
| IPv6 and MAC addresses | 0% are one token; a MAC tail reads as a `TIME` | Answered by the catalog's `IPV6` and `MAC_ADDRESS`, which also take the tail from `TIME` |
| Amounts with a magnitude or a leading code | more than half of ai4privacy amounts | `$5k`, `0.6m`; `USD 5`, `Rp 500`. A leading code brings back collisions (`K9`, `R2`) |
| Possessives | 4.5% of first names are `Abby's` | Cut `'s` off a word, or leave it to the consumer |
| `para`, `K` and other currency words | 45 of 71 stray `CURRENCY` tokens in TAB | Prune the currency list to names nobody uses as words |
