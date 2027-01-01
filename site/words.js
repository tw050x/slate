// The time in words, the way people say it in the visitor's language. The same phrases as the
// app's, from src/words.rs: change both together.

const LANGUAGES = [
  {
    codes: ['en'],
    hours: ['twelve', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven'],
    midnight: null,
    fives: ['{h} o’clock', 'five past {h}', 'ten past {h}', 'quarter past {h}', 'twenty past {h}', 'twenty-five past {h}', 'half past {h}', 'twenty-five to {n}', 'twenty to {n}', 'quarter to {n}', 'ten to {n}', 'five to {n}'],
    justPast: 'just past ',
    nearly: 'nearly ',
    fixes: [],
  },
  {
    codes: ['de'],
    hours: ['zwölf', 'eins', 'zwei', 'drei', 'vier', 'fünf', 'sechs', 'sieben', 'acht', 'neun', 'zehn', 'elf'],
    midnight: null,
    fives: ['{h} Uhr', 'fünf nach {h}', 'zehn nach {h}', 'Viertel nach {h}', 'zwanzig nach {h}', 'fünf vor halb {n}', 'halb {n}', 'fünf nach halb {n}', 'zwanzig vor {n}', 'Viertel vor {n}', 'zehn vor {n}', 'fünf vor {n}'],
    justPast: 'kurz nach ',
    nearly: 'gleich ',
    fixes: [['eins Uhr', 'ein Uhr']],
  },
  {
    codes: ['fr'],
    hours: ['midi', 'une heure', 'deux heures', 'trois heures', 'quatre heures', 'cinq heures', 'six heures', 'sept heures', 'huit heures', 'neuf heures', 'dix heures', 'onze heures'],
    midnight: 'minuit',
    fives: ['{h}', '{h} cinq', '{h} dix', '{h} et quart', '{h} vingt', '{h} vingt-cinq', '{h} et demie', '{n} moins vingt-cinq', '{n} moins vingt', '{n} moins le quart', '{n} moins dix', '{n} moins cinq'],
    justPast: 'juste après ',
    nearly: 'presque ',
    fixes: [['midi et demie', 'midi et demi'], ['minuit et demie', 'minuit et demi']],
  },
  {
    codes: ['es'],
    hours: ['las doce', 'la una', 'las dos', 'las tres', 'las cuatro', 'las cinco', 'las seis', 'las siete', 'las ocho', 'las nueve', 'las diez', 'las once'],
    midnight: null,
    fives: ['{h}', '{h} y cinco', '{h} y diez', '{h} y cuarto', '{h} y veinte', '{h} y veinticinco', '{h} y media', '{n} menos veinticinco', '{n} menos veinte', '{n} menos cuarto', '{n} menos diez', '{n} menos cinco'],
    justPast: 'poco más de ',
    nearly: 'casi ',
    fixes: [],
  },
  {
    codes: ['it'],
    hours: ['le dodici', 'l’una', 'le due', 'le tre', 'le quattro', 'le cinque', 'le sei', 'le sette', 'le otto', 'le nove', 'le dieci', 'le undici'],
    midnight: null,
    fives: ['{h}', '{h} e cinque', '{h} e dieci', '{h} e un quarto', '{h} e venti', '{h} e venticinque', '{h} e mezza', '{n} meno venticinque', '{n} meno venti', '{n} meno un quarto', '{n} meno dieci', '{n} meno cinque'],
    justPast: 'poco dopo ',
    nearly: 'quasi ',
    fixes: [],
  },
  {
    codes: ['pt'],
    hours: ['doze', 'uma', 'duas', 'três', 'quatro', 'cinco', 'seis', 'sete', 'oito', 'nove', 'dez', 'onze'],
    midnight: null,
    fives: ['{h} horas', '{h} e cinco', '{h} e dez', '{h} e quinze', '{h} e vinte', '{h} e vinte e cinco', '{h} e meia', 'vinte e cinco para as {n}', 'vinte para as {n}', 'quinze para as {n}', 'dez para as {n}', 'cinco para as {n}'],
    justPast: 'pouco mais de ',
    nearly: 'quase ',
    fixes: [['uma horas', 'uma hora'], ['para as uma', 'para a uma']],
  },
  {
    codes: ['nl'],
    hours: ['twaalf', 'één', 'twee', 'drie', 'vier', 'vijf', 'zes', 'zeven', 'acht', 'negen', 'tien', 'elf'],
    midnight: null,
    fives: ['{h} uur', 'vijf over {h}', 'tien over {h}', 'kwart over {h}', 'tien voor half {n}', 'vijf voor half {n}', 'half {n}', 'vijf over half {n}', 'tien over half {n}', 'kwart voor {n}', 'tien voor {n}', 'vijf voor {n}'],
    justPast: 'iets na ',
    nearly: 'bijna ',
    fixes: [],
  },
  {
    codes: ['sv'],
    hours: ['tolv', 'ett', 'två', 'tre', 'fyra', 'fem', 'sex', 'sju', 'åtta', 'nio', 'tio', 'elva'],
    midnight: null,
    fives: ['klockan {h}', 'fem över {h}', 'tio över {h}', 'kvart över {h}', 'tjugo över {h}', 'fem i halv {n}', 'halv {n}', 'fem över halv {n}', 'tjugo i {n}', 'kvart i {n}', 'tio i {n}', 'fem i {n}'],
    justPast: 'strax efter ',
    nearly: 'nästan ',
    fixes: [],
  },
  {
    codes: ['da'],
    hours: ['tolv', 'et', 'to', 'tre', 'fire', 'fem', 'seks', 'syv', 'otte', 'ni', 'ti', 'elleve'],
    midnight: null,
    fives: ['klokken {h}', 'fem over {h}', 'ti over {h}', 'kvart over {h}', 'tyve over {h}', 'fem i halv {n}', 'halv {n}', 'fem over halv {n}', 'tyve i {n}', 'kvart i {n}', 'ti i {n}', 'fem i {n}'],
    justPast: 'kort efter ',
    nearly: 'næsten ',
    fixes: [],
  },
  {
    codes: ['nb', 'no', 'nn'],
    hours: ['tolv', 'ett', 'to', 'tre', 'fire', 'fem', 'seks', 'sju', 'åtte', 'ni', 'ti', 'elleve'],
    midnight: null,
    fives: ['klokken {h}', 'fem over {h}', 'ti over {h}', 'kvart over {h}', 'ti på halv {n}', 'fem på halv {n}', 'halv {n}', 'fem over halv {n}', 'ti over halv {n}', 'kvart på {n}', 'ti på {n}', 'fem på {n}'],
    justPast: 'like etter ',
    nearly: 'nesten ',
    fixes: [],
  },
];

// The first of these languages that is known here, or else English.
export function pick(preferred) {
  for (const language of preferred) {
    const code = language.split(/[-_]/)[0].toLowerCase();
    const known = LANGUAGES.find((each) => each.codes.includes(code));
    if (known) return known;
  }
  return LANGUAGES[0];
}

// The nearest five minutes, and which side of that it is.
export function inWords(language, hour, minute) {
  const name = (h) => (h % 24 === 0 && language.midnight) || language.hours[h % 12];
  const side = ['', language.justPast, language.justPast, language.nearly, language.nearly][minute % 5];
  const fives = Math.floor((minute + 2) / 5);
  const now = hour + Math.floor(fives / 12); // nearly the next hour
  let time = language.fives[fives % 12].replace('{h}', name(now)).replace('{n}', name(now + 1));
  for (const [from, to] of language.fixes) time = time.replace(from, to);
  return side + time;
}
