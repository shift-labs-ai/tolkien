# Where the catalog's forms come from

Each matcher of the catalog takes its form from a standard, from the page
of the vendor that issues the thing, or from usage where nothing is
written down. This table says which, and where the matcher departs from
its source. It is the `source` of each `Entry` in `rust/src/catalog.rs`,
and a test keeps the two the same.

The sources were read on 24 November 2026, and those of `HTTP_COOKIE`,
`URI_WITH_PASSWORD`, `CH_AHV`, `DE_PENSION_NUMBER`, `FR_NIR`, `UK_NINO`,
`UK_POSTCODE`, `UK_VEHICLE_REGISTRATION`, `US_ZIP_PLUS_4`, `ISIN`,
`VIN`, `RU_MOBILE_NUMBER`, and the prefixes of `CARD_NUMBER`, on
27 November 2026, those of `UK_DRIVING_LICENCE` and `CH_UID` on
28 November 2026, and those of the national numbers from `ES_NIE` to
`GR_AFM` and the lengths of IBANs by country on 30 November 2026. A
vendor changes its token formats without notice: GitHub says its tokens may grow to 255 characters,
which is why no length here is exact where a vendor gives none.

| Kind | Source |
|---|---|
| `AWS_ACCESS_KEY_ID` | AWS IAM User Guide, IAM identifiers: `AKIA` is an access key and `ASIA` a temporary one. AWS does not publish the alphabet; base32 is that of its examples and of the gitleaks rule |
| `GITHUB_TOKEN` | GitHub Docs, About authentication to GitHub, for the prefixes; GitHub Blog, Behind GitHub's new authentication token formats (2021), for the 36 characters. The 82 after `github_pat_` are from the gitleaks rule, not from GitHub |
| `SLACK_TOKEN` | Slack developer docs, Tokens: `xoxb-`, `xoxp-`, `xapp-`, `xwfp-`, `xoxe.xapp-`. The older and rotating prefixes are from the gitleaks rules. Slack publishes no length |
| `STRIPE_KEY` | Stripe Docs, API keys: secret, publishable and restricted keys in test and live mode. Stripe publishes no length |
| `GOOGLE_API_KEY` | Not published by Google: the gitleaks rule `gcp-api-key` |
| `NPM_TOKEN` | GitHub Changelog, npm has a new access token format (2021): the prefix, and the format of GitHub's tokens |
| `JWT` | RFC 7519 and RFC 7515: three base64url parts; a JSON object in base64url starts with `eyJ`; an unsecured JWT has an empty signature (RFC 7519, section 6) |
| `PEM_HEADER` | RFC 7468, section 3: a label does not start or end with a space, and holds no two together. The standard allows any printable character but a hyphen in it, and a hyphen between words; the labels in use are words in capitals and digits |
| `HTTP_COOKIE` | RFC 6265, section 4.1.1, for the value and the attributes; `SameSite` from RFC 6265bis and `Partitioned` from CHIPS. A name is letters, digits, `_`, `.` and `-`, fewer marks than the standard's token has. A cookie with no attribute is a name, `=` and a value, which anything is, and is not taken |
| `CIDR` | RFC 4632, section 3.1: a prefix length from 0 to 32 |
| `IPV4` | RFC 3986, section 3.2.2, `IPv4address`. Four numbers before a full stop and a letter or a digit are the start of a longer dotted code, and are not taken |
| `IPV6` | RFC 4291, section 2.2. A zone after `%` (RFC 4007) is not read |
| `MAC_ADDRESS` | IEEE 802 as summarised in Wikipedia, MAC address: hyphens or colons between pairs, or the three groups of four that Cisco writes. Twelve hex digits with no separator are not taken |
| `URI_WITH_PASSWORD` | RFC 3986, section 3.2.1, `userinfo`, where the `user:password` form is described and deprecated; database and broker addresses still carry it |
| `URI` | RFC 3986 for the characters; the IANA registry of URI schemes for the schemes. `ftps`, `s3`, `gs`, `amqp`, `amqps`, `mysql`, `postgres`, `postgresql` and `mongodb+srv` are not registered and are taken because they are in use |
| `UUID` | RFC 9562, section 4 |
| `ETHEREUM_ADDRESS` | ERC-55: `0x` and 40 hex digits in any case. The checksum in the case of the letters is not checked |
| `HASH` | The digest lengths of MD5 (RFC 1321) and of SHA-1 and SHA-2 (FIPS 180-4), in hex |
| `HEX_NUMBER` | The `0x` literal of C and of the languages after it |
| `VERSION` | Semantic Versioning 2.0.0, items 9 and 10, with the `v` that tags carry. Two to four numbers are taken, where SemVer has three |
| `SCIENTIFIC_NUMBER` | The E notation of programming languages and of IEEE 754 decimal strings |
| `HEX_COLOR` | CSS Color Module Level 4, the hex notations. Three, four or eight digits with no letter are left out, a departure: they are more often the number of an issue or of an account |
| `FILE_PATH` | POSIX path notation. An absolute path is not taken: `/` starts too much else. Nor is `./configure`: after `./` a second slash or a full stop is asked for, since `Mr./Ms` is not a path |
| `WINDOWS_PATH` | Microsoft Learn, Naming Files, Paths, and Namespaces. A name may hold spaces and more marks than are taken here |
| `UTC_OFFSET` | The offsets in use, from UTC-12:00 to UTC+14:00 on the hour or at 30 or 45 minutes (Wikipedia, List of UTC offsets) |
| `ISBN` | The ISBN Users' Manual as summarised in Wikipedia, ISBN: 13 digits in five parts after `978` or `979`, or 10 in four parts with a check character that may be `X` |
| `IMEI` | 3GPP TS 23.003 as summarised in Wikipedia, International Mobile Equipment Identity: `AA-BBBBBB-CCCCCC-D`, and `-EE` for an IMEISV |
| `US_SSN` | Social Security Administration, as summarised in Wikipedia, Social Security number: `AAA-GG-SSSS` and the numbers never assigned. A space or a full stop for the dash is usage |
| `CH_AHV` | Federal Social Insurance Office, Die AHV-Nummer: 13 digits that start with the country code 756. The groups of 3, 4, 4 and 2 with full stops are how an insurance card prints it; a space or a dash for the full stop is usage. Without a separator it is any number of 13 digits and is not taken. The last digit is a check digit, which is not computed |
| `DE_PENSION_NUMBER` | § 147 SGB VI and § 2 VKVV: the area number of the insurer, day, month and year of birth in two digits each, the first letter of the name at birth, a serial number and a check digit. The day is not checked: it is 00 where it is not known, and 32 or 64 more where the serial numbers of a day ran out. The law fixes no way of writing it: the spaces between its parts and the pairs are usage. The check digit is not computed |
| `FR_NIR` | INSEE, Comment est constitué mon NIR, and décret n° 82-103, article 4: sex, year and month of birth, place of birth in five characters (a department of two digits, or `2A` and `2B` for Corsica, and a commune), an order of three digits, and a key of two. The spaces between the parts are how a card prints it; a dash or a full stop for the space, and the place in one group of five, are usage. The month is not checked: codes from 20 up stand for one that is not known. Written with nothing between its parts it is 13 or 15 digits, which is any number, and is not taken; the key is not computed |
| `UK_NINO` | HM Revenue and Customs, National Insurance Manual NIM39110: two prefix letters, six digits and a suffix `A` to `D`. `D`, `F`, `I`, `Q`, `U` and `V` stand in neither prefix letter, and `O` not in the second; the prefixes that are never issued (`BG`, `GB`, `NK`, `KN`, `TN`, `NT`, `ZZ`) are not left out |
| `UK_POSTCODE` | Royal Mail, the Postcode Address File, as summarised in Wikipedia, Postcodes in the United Kingdom: the six forms `A9 9AA`, `A99 9AA`, `A9A 9AA`, `AA9 9AA`, `AA99 9AA` and `AA9A 9AA`. Which letters stand where is not checked, and an outward code alone is not taken |
| `UK_DRIVING_LICENCE` | Driver and Vehicle Licensing Agency, INS57P, How to check your driver number: `MORGA 657054 SM 9IJ`, the first five letters of the surname made up with 9, the year of birth in the first and last digit with the month between them (5 added to its first digit for a woman) and the day, the two initials with 9 for a second that is missing, and computer check characters. The groups are how the leaflet prints it; a full stop or a dash for the space is usage. The check characters are not computed, and the licences of Northern Ireland, which are eight digits, are not taken |
| `UK_VEHICLE_REGISTRATION` | Driver and Vehicle Licensing Agency, INF104, section 3, the format in use since 1 September 2001: a memory tag of two letters, an age identifier of two digits and three letters at random. `I`, `Q` and `Z` stand in no memory tag, and `I` and `Q` in no registration of this format. Which tags and age identifiers are issued is not checked, and the older formats are not taken |
| `US_ZIP_PLUS_4` | United States Postal Service, Domestic Mail Manual 602, section 1.8.2: five digits, a hyphen and four digits. Five digits alone are any number and are not taken |
| `CARD_NUMBER` | ISO/IEC 7812 for the 19 digits at the most, and the prefixes and lengths of Wikipedia, Payment card number, read on 27 November 2026: Visa (4; 13, 16 or 19 digits), Mastercard (51 to 55, 2221 to 2720; 16), American Express (34, 37; 15), Diners Club (30, 36, 38, 39; 14 to 19), Discover (6011, 644 to 649, 65; 16 to 19), JCB (3528 to 3589; 16 to 19), UnionPay (62; 16 to 19), Mir (2200 to 2204; 16 to 19) and Maestro (5018, 5020, 5038, 5893, 6304, 6759, 6761 to 6763; 12 to 19). A network changes its ranges, and the regional networks are not taken. Twelve digits or more together are the whole number: what follows a space is not a group of it. The last digit is the check digit of Luhn's formula (ISO/IEC 7812-1, annex B) |
| `LIKE_CARD_NUMBER` | The form of `CARD_NUMBER`, without the check digit of ISO/IEC 7812-1. Given after `CARD_NUMBER`, it takes what fails that check, so that no shorter number is read out of it |
| `VIN` | 49 CFR 565.13 and 565.15, which follow ISO 3779: seventeen characters, capitals, of the letters without `I`, `O` and `Q` and the digits, the last four numeric for every vehicle. Seventeen digits alone are any number and are not taken. The check digit at the ninth place is asked of vehicles for the United States only, and is not computed. Given before `IBAN`: seventeen such characters may pass its check, and no country's IBAN has seventeen (Wikipedia, International Bank Account Number, IBAN formats by country, read on 30 November 2026) |
| `IBAN` | ISO 13616 as summarised in Wikipedia, International Bank Account Number: up to 34 characters, 15 at the least, printed in groups of four. The two digits are check digits: with the first four characters moved to the end and each letter read as a number from 10 to 35, the whole number leaves 1 when divided by 97 (ISO 7064, MOD 97-10). The length each country gives its numbers is not checked |
| `CH_UID` | Federal Statistical Office, Allgemeines zur UID: the country's letters `CHE` and nine digits, written through (`CHE123456789`) or with a dash and full stops (`CHE-123.456.789`), and in no other way. What follows it (`MWST`, `HR`) is no part of it. The last digit is a check digit, which is not computed |
| `ISIN` | ISO 6166 as summarised in Wikipedia, International Securities Identification Number: a country code, a national identifier of nine characters and a check digit, which is that of Luhn's formula over the digits, each letter read as a number from 10 to 35. The country code is not checked against ISO 3166 |
| `LIKE_IBAN` | The form of `IBAN`, without the check of ISO 7064. Given after `IBAN`, it takes what fails that check, so that no shorter number is read out of it |
| `BITCOIN_ADDRESS` | Bitcoin Wiki, Invoice address, for the 26 to 35 base58 characters; BIP 173 and BIP 350 for bech32 |
| `CASHTAG` | twitter-text, the cashtag rule. Twitter takes any case; capitals alone are taken here, since `$path` is more often a variable |
| `COORDINATES` | ISO 6709, decimal degrees, and its annex on how a person reads them: the degree sign and `N`, `S`, `E` or `W` after the number. The brackets, the count of decimals and the letters are what sets a pair apart from two numbers |
| `RU_MOBILE_NUMBER` | The Russian system and plan of numbering (order 142 of the Ministry of Information Technologies and Communications, 2006): the prefix `8` for a call inside the country, a code `9XX` for the mobile networks and a subscriber's number of seven digits. The groups of three, two and two are usage. With `+7` for the `8` it is a `PHONE_NUMBER`. The codes of regions are not taken: `8` and ten digits are any number |
| `ES_NIE` | Ministerio del Interior, as summarised in Wikipedia, Número de identidad de extranjero: the letter stands for 0, 1 or 2, and the check letter is that of the DNI over the eight digits so read. The dashes are usage (checked against python-stdnum 2.2) |
| `ES_DNI` | Real Decreto 1553/2005, article 11, as summarised in Wikipedia, National identification number, Spain: `00000000-A`, the letter being that at the place of the number modulo 23 in `TRWAGMYFPDXBNJZSQVHLCKE` (checked against python-stdnum 2.2) |
| `IT_CODICE_FISCALE` | Decreto ministeriale 23 dicembre 1976, as summarised in Wikipedia, Codice fiscale: sixteen characters, the month one of `ABCDEHLMPRST`, the day with 40 added for a woman, and a check letter from the sum of the characters at odd and even places modulo 26. A digit may be one of `LMNPQRSTUV` where two persons would share a code. The code of eleven digits of a company is not taken (checked against python-stdnum 2.2) |
| `FI_HETU` | Digital and Population Data Services Agency, as summarised in Wikipedia, National identification number, Finland: `DDMMYYCZZZQ`, the century sign one of `+`, `-`, `U` to `Y` and `A` to `F`, the individual number 002 to 899, and the check character at the place of `DDMMYYZZZ` modulo 31 in `0123456789ABCDEFHJKLMNPRSTUVWXY` (checked against python-stdnum 2.2) |
| `SE_PERSONNUMMER` | Skatteverket, as summarised in Wikipedia, Personal identity number (Sweden): `YYMMDD-NNGC`, a plus for the dash from the age of 100, the year in four digits where a register writes it so, 60 added to the day for a coordination number, and the check digit of Luhn's formula over the ten digits. Written with nothing between its parts it is any number of ten digits and is not taken (checked against python-stdnum 2.2) |
| `DK_CPR` | CPR-kontoret, as summarised in Wikipedia, Personal identification number (Denmark): `DDMMYY-SSSS`. The check digit of modulus 11 is not asked: numbers without it are issued since 2007. Nor is the century the seventh digit says: a date that is still to come is not refused. Without the dash it is any number of ten digits and is not taken (its date checked against python-stdnum 2.2) |
| `CZ_RODNE_CISLO` | Zákon č. 133/2000 Sb., § 13, as summarised in Wikipedia, National identification number, Czech Republic: `YYMMDD/SSSC`, 50 added to the month for a woman and 20 where the numbers of a day ran out, and three digits after the slash for a person born before 1954, whose year is so none from 54 to 79. The first nine digits modulo 11, and 0 for 10, are the last. Without the slash it is any number and is not taken (checked against python-stdnum 2.2) |
| `RU_SNILS` | Pension Fund of the Russian Federation, as summarised in Wikipedia, Контрольное число, СНИЛС: `XXX-XXX-XXX YY`, the check number being the sum of the nine digits, each times its place counted from the right, modulo 101, and 00 for 100. Written as eleven digits together it is any number and is not taken |
| `US_ITIN` | Internal Revenue Service, Individual Taxpayer Identification Number: nine digits written as a social security number is, which start with 9 and have a fourth and fifth digit from 50 to 65, 70 to 88, 90 to 92 or 94 to 99 (IRS Publication 1915, as summarised in Wikipedia, Individual Taxpayer Identification Number). The service has widened the ranges and may again |
| `RO_CNP` | Legea nr. 119/1996, as summarised in Wikipedia, National identification number, Romania: the digits times those of `279146358279`, summed, modulo 11, and 1 for 10, are the last. The county is not checked (checked against python-stdnum 2.2) |
| `RU_INN` | Federal Tax Service, order ММВ-7-6/435@ (2012), as summarised in python-stdnum 2.2, ru.inn: the first ten digits times 7, 2, 4, 10, 3, 5, 9, 4, 6 and 8, summed, modulo 11 and then 10, are the eleventh, and the first eleven times 3 and the same weights the twelfth. The number of ten digits of a company is not taken |
| `NO_FODSELSNUMMER` | Skatteetaten, as summarised in Wikipedia, National identification number, Norway: `DDMMYY`, an individual number of three digits and two check digits, each from a weighted sum modulo 11. The individual number is in the range its year of birth has, and 40 is added to the day of a D-number and to the month of an H-number (checked against python-stdnum 2.2) |
| `PL_PESEL` | Ustawa o ewidencji ludności, as summarised in Wikipedia, PESEL: `YYMMDDZZZXQ`, 20, 40, 60 or 80 added to the month for the century, and a check digit from the digits times 1, 3, 7, 9 in turn (checked against python-stdnum 2.2) |
| `GR_AMKA` | ΗΔΙΚΑ, What is AMKA: `DDMMYY`, a serial number of four digits and a check digit, which is that of Luhn's formula (checked against python-stdnum 2.2) |
| `BR_CPF` | Receita Federal, as summarised in Wikipedia, Cadastro de Pessoas Físicas: `000.000.000-00`, each check digit from a weighted sum modulo 11 (checked against python-stdnum 2.2) |
| `TR_KIMLIK` | Nüfus ve Vatandaşlık İşleri Genel Müdürlüğü, as summarised in Wikipedia, Turkish Identification Number: eleven digits with two trailing check digits (checked against python-stdnum 2.2, tr.tckimlik) |
| `DE_STEUER_ID` | § 139b Abgabenordnung and the Bundeszentralamt für Steuern, as summarised in Wikipedia, Steuerliche Identifikationsnummer: among the first ten digits exactly one stands twice or three times, and the eleventh is the check digit of ISO 7064, MOD 11,10. The groups are how the office prints it (checked against python-stdnum 2.2) |
| `HU_ADOAZONOSITO` | 1996. évi XX. törvény, as summarised in Wikipedia, Adóazonosító jel: ten digits, the first an 8 for a private person, five for the day of birth counted from 1867 and three of a serial number; the digits, each times its place, summed, modulo 11 are the tenth |
| `UA_RNOKPP` | Law of Ukraine 320/94-ВР, as summarised in Wikipedia, РНОКПП: ten digits, five for the day of birth counted from 1900, four of a serial number and a check digit from the digits times -1, 5, 7, 9, 4, 6, 10, 5 and 7, summed, modulo 11 and then 10 (checked against python-stdnum 2.2) |
| `GB_NHS` | NHS England, NHS number, as summarised in Wikipedia, NHS number: ten digits shown as `3 3 4`, the tenth a check digit of modulus 11 over the first nine times 10 down to 2; a number whose check would be 10 is not issued (checked against python-stdnum 2.2) |
| `NL_BSN` | Wet algemene bepalingen burgerservicenummer, as summarised in Wikipedia, Burgerservicenummer: nine digits that pass the elfproef, the first eight times 9 down to 2 less the ninth being one that eleven divides. A number written with eight digits, its first zero left out, is not taken (checked against python-stdnum 2.2) |
| `PT_NIF` | Decreto-Lei n.º 14/2013, as summarised in python-stdnum 2.2, pt.nif: nine digits, the first eight times 9 down to 2, summed, give the ninth by modulus 11. What the first digit says of the taxpayer is not checked |
| `IL_ID` | Population and Immigration Authority, as summarised in Wikipedia, National identification number, Israel: a prefix of one digit, seven digits and a check digit, which is that of Luhn's formula. A number written with fewer digits, its first zeros left out, is not taken (checked against python-stdnum 2.2) |
| `GR_AFM` | Ανεξάρτητη Αρχή Δημοσίων Εσόδων, as summarised in python-stdnum 2.2, gr.vat: nine digits, the first eight each times a power of two from 256 down to 2, summed, modulo 11 and then 10, are the ninth |
| `PHONE_NUMBER` | ITU-T E.164 for the 15 digits at the most, and E.123, section 2.7, for an extension: the word for it or its short form after the number, and then its digits. The grouping is usage, not a standard, and so is `x` |
| `ORDINAL` | English usage |
| `FRACTION` | English usage |
| `DURATION` | English usage, and the SI symbols `s`, `ms`, `min` and `h` |
| `MEASUREMENT` | The SI Brochure for the metric symbols; English usage for the names and the other units |
| `ABBREVIATION` | English usage |
| `EMOTICON` | Wikipedia, List of emoticons, the Western ones |

## What was not found

- **Lengths of Slack and Stripe keys.** Neither vendor publishes one. The
  matchers take ten and sixteen characters at the least after the prefix.
- **The alphabet of an AWS access key ID and the form of a Google API
  key.** Neither vendor publishes them. Both are taken from gitleaks, whose
  rules are used widely enough to have been corrected against real keys.
- **The Social Security Administration's own page** on the numbers it
  never assigns refused the request; the rule is taken from Wikipedia's
  summary of it.
- **ISO and 3GPP standards** (IBAN, ISIN, card numbers, ISBN, IMEI,
  coordinates) are not free to read. Their rules are taken from
  Wikipedia's summaries.
- **The laws and the agencies' own pages of the national numbers.**
  Their forms and check digits are taken from Wikipedia's summaries and
  from python-stdnum 2.2, which names its sources, and each check was
  run against that library's on 800 numbers, right and wrong. Two
  differ from it by their sources: a `DK_CPR` is not refused for a date
  still to come, and a `US_ITIN` has the ranges of IRS Publication
  1915, which the library has not all of.
- **The Hungarian TAJ number** (social insurance): no source was found
  for its check. The tax number of a person is here.
- **A passport, an identity card's document number, a number plate**
  of each country: most have no check, and are not here.

## What a form cannot say

A matcher checks shape, and some check their digits as well: an `IBAN`
has the check digits of mod 97, a `CARD_NUMBER` and an `ISIN` the
check digit of Luhn's formula, and a national number the check its
source gives it. What is written as an IBAN or a card number and fails
is a `LIKE_IBAN` or a `LIKE_CARD_NUMBER`. The others have a check of
their own that a caller can run on the token: the Luhn digit of an
IMEI, the check digit of an ISBN, the checksum in the case of an
Ethereum address, the checksum of a Bitcoin
address, the checksum in the last six characters of a GitHub token, the
EAN-13 digit of a Swiss AHV number, the check digit of a German pension
number (§ 2 (6) VKVV) and the key of a French NIR, which is 97 less the
number modulo 97.
