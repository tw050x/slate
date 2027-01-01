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
    mistakes: { twelve: 'twelbe', one: 'onw', two: 'twk', three: 'thrwe', four: 'foir', five: 'fivw', six: 'skx', seven: 'sevwn', eight: 'eihht', nine: 'ninw', ten: 'twn', eleven: 'elevwn', clock: 'clovk', quarter: 'quartwr', twenty: 'twemty', half: 'hakf', past: 'pzst', just: 'jusr', nearly: 'nearky' },
  },
  {
    codes: ['de'],
    hours: ['zwölf', 'eins', 'zwei', 'drei', 'vier', 'fünf', 'sechs', 'sieben', 'acht', 'neun', 'zehn', 'elf'],
    midnight: null,
    fives: ['{h} Uhr', 'fünf nach {h}', 'zehn nach {h}', 'Viertel nach {h}', 'zwanzig nach {h}', 'fünf vor halb {n}', 'halb {n}', 'fünf nach halb {n}', 'zwanzig vor {n}', 'Viertel vor {n}', 'zehn vor {n}', 'fünf vor {n}'],
    justPast: 'kurz nach ',
    nearly: 'gleich ',
    fixes: [['eins Uhr', 'ein Uhr']],
    mistakes: { zwölf: 'zwölg', eins: 'eims', zwei: 'zwri', drei: 'dtei', vier: 'virr', fünf: 'fünv', sechs: 'sechd', sieben: 'siebrn', acht: 'axht', neun: 'nrun', zehn: 'zrhn', elf: 'rlf', Uhr: 'Uhe', nach: 'nsch', Viertel: 'Viertrl', zwanzig: 'zwamzig', halb: 'hslb', vor: 'vpr', kurz: 'kurx', gleich: 'gleoch' },
  },
  {
    codes: ['fr'],
    hours: ['midi', 'une heure', 'deux heures', 'trois heures', 'quatre heures', 'cinq heures', 'six heures', 'sept heures', 'huit heures', 'neuf heures', 'dix heures', 'onze heures'],
    midnight: 'minuit',
    fives: ['{h}', '{h} cinq', '{h} dix', '{h} et quart', '{h} vingt', '{h} vingt-cinq', '{h} et demie', '{n} moins vingt-cinq', '{n} moins vingt', '{n} moins le quart', '{n} moins dix', '{n} moins cinq'],
    justPast: 'juste après ',
    nearly: 'presque ',
    fixes: [['midi et demie', 'midi et demi'], ['minuit et demie', 'minuit et demi']],
    mistakes: { midi: 'mifi', minuit: 'minuiy', une: 'unr', deux: 'drux', trois: 'troid', quatre: 'quatrr', cinq: 'cimq', six: 'sjx', sept: 'srpt', huit: 'huir', neuf: 'nruf', dix: 'djx', onze: 'onzr', heure: 'heurz', heures: 'heurrs', quart: 'quarr', vingt: 'vimgt', demie: 'demje', demi: 'demj', moins: 'moims', juste: 'jusre', après: 'aprèd', presque: 'presqie' },
  },
  {
    codes: ['es'],
    hours: ['las doce', 'la una', 'las dos', 'las tres', 'las cuatro', 'las cinco', 'las seis', 'las siete', 'las ocho', 'las nueve', 'las diez', 'las once'],
    midnight: null,
    fives: ['{h}', '{h} y cinco', '{h} y diez', '{h} y cuarto', '{h} y veinte', '{h} y veinticinco', '{h} y media', '{n} menos veinticinco', '{n} menos veinte', '{n} menos cuarto', '{n} menos diez', '{n} menos cinco'],
    justPast: 'poco más de ',
    nearly: 'casi ',
    fixes: [],
    mistakes: { doce: 'docr', una: 'unz', dos: 'dps', tres: 'trws', cuatro: 'cuatrp', cinco: 'cimco', seis: 'sris', siete: 'siwte', ocho: 'ochp', nueve: 'nurve', diez: 'dirz', once: 'oncr', cuarto: 'cuartp', veinte: 'veimte', veinticinco: 'veintixinco', media: 'mrdia', menos: 'menps', poco: 'pocp', más: 'mád', casi: 'cssi' },
  },
  {
    codes: ['it'],
    hours: ['le dodici', 'l’una', 'le due', 'le tre', 'le quattro', 'le cinque', 'le sei', 'le sette', 'le otto', 'le nove', 'le dieci', 'le undici'],
    midnight: null,
    fives: ['{h}', '{h} e cinque', '{h} e dieci', '{h} e un quarto', '{h} e venti', '{h} e venticinque', '{h} e mezza', '{n} meno venticinque', '{n} meno venti', '{n} meno un quarto', '{n} meno dieci', '{n} meno cinque'],
    justPast: 'poco dopo ',
    nearly: 'quasi ',
    fixes: [],
    mistakes: { dodici: 'dodoci', una: 'unz', due: 'dur', tre: 'trw', quattro: 'quattrp', cinque: 'cinqie', sei: 'swi', sette: 'settw', otto: 'ottp', nove: 'novr', dieci: 'dirci', undici: 'umdici', quarto: 'quartp', venti: 'vemti', venticinque: 'ventixinque', mezza: 'mezzs', meno: 'menp', poco: 'pocp', dopo: 'dopp', quasi: 'qussi' },
  },
  {
    codes: ['pt'],
    hours: ['doze', 'uma', 'duas', 'três', 'quatro', 'cinco', 'seis', 'sete', 'oito', 'nove', 'dez', 'onze'],
    midnight: null,
    fives: ['{h} horas', '{h} e cinco', '{h} e dez', '{h} e quinze', '{h} e vinte', '{h} e vinte e cinco', '{h} e meia', 'vinte e cinco para as {n}', 'vinte para as {n}', 'quinze para as {n}', 'dez para as {n}', 'cinco para as {n}'],
    justPast: 'pouco mais de ',
    nearly: 'quase ',
    fixes: [['uma horas', 'uma hora'], ['para as uma', 'para a uma']],
    mistakes: { doze: 'dozr', uma: 'umz', duas: 'duzs', três: 'trêd', quatro: 'quatrp', cinco: 'cimco', seis: 'sris', sete: 'setr', oito: 'oitp', nove: 'novr', dez: 'drz', onze: 'onzr', horas: 'hotas', hora: 'horz', quinze: 'quimze', vinte: 'vimte', meia: 'mwia', para: 'psra', pouco: 'poucp', mais: 'mzis', quase: 'quasr' },
  },
  {
    codes: ['nl'],
    hours: ['twaalf', 'één', 'twee', 'drie', 'vier', 'vijf', 'zes', 'zeven', 'acht', 'negen', 'tien', 'elf'],
    midnight: null,
    fives: ['{h} uur', 'vijf over {h}', 'tien over {h}', 'kwart over {h}', 'tien voor half {n}', 'vijf voor half {n}', 'half {n}', 'vijf over half {n}', 'tien over half {n}', 'kwart voor {n}', 'tien voor {n}', 'vijf voor {n}'],
    justPast: 'iets na ',
    nearly: 'bijna ',
    fixes: [],
    mistakes: { twaalf: 'twaalg', één: 'éém', twee: 'twre', drie: 'drje', vier: 'virr', vijf: 'vijv', zes: 'zrs', zeven: 'zevrn', acht: 'axht', negen: 'negem', tien: 'tirn', elf: 'rlf', uur: 'uut', over: 'ovrr', kwart: 'kwarr', voor: 'vopr', half: 'hakf', iets: 'ietd', bijna: 'bijma' },
  },
  {
    codes: ['sv'],
    hours: ['tolv', 'ett', 'två', 'tre', 'fyra', 'fem', 'sex', 'sju', 'åtta', 'nio', 'tio', 'elva'],
    midnight: null,
    fives: ['klockan {h}', 'fem över {h}', 'tio över {h}', 'kvart över {h}', 'tjugo över {h}', 'fem i halv {n}', 'halv {n}', 'fem över halv {n}', 'tjugo i {n}', 'kvart i {n}', 'tio i {n}', 'fem i {n}'],
    justPast: 'strax efter ',
    nearly: 'nästan ',
    fixes: [],
    mistakes: { tolv: 'tolb', ett: 'rtt', två: 'tbå', tre: 'trw', fyra: 'fyrs', fem: 'frm', sex: 'swx', sju: 'sji', åtta: 'åtts', nio: 'nii', tio: 'tii', elva: 'elvs', klockan: 'klovkan', över: 'övrr', kvart: 'kvarr', tjugo: 'tjugp', halv: 'hakv', strax: 'strzx', efter: 'eftwr', nästan: 'nästsn' },
  },
  {
    codes: ['da'],
    hours: ['tolv', 'et', 'to', 'tre', 'fire', 'fem', 'seks', 'syv', 'otte', 'ni', 'ti', 'elleve'],
    midnight: null,
    fives: ['klokken {h}', 'fem over {h}', 'ti over {h}', 'kvart over {h}', 'tyve over {h}', 'fem i halv {n}', 'halv {n}', 'fem over halv {n}', 'tyve i {n}', 'kvart i {n}', 'ti i {n}', 'fem i {n}'],
    justPast: 'kort efter ',
    nearly: 'næsten ',
    fixes: [],
    mistakes: { tolv: 'tolb', et: 'rt', to: 'tp', tre: 'trw', fire: 'firw', fem: 'frm', seks: 'srks', syv: 'syb', otte: 'ottr', ni: 'nj', ti: 'tj', elleve: 'ellrve', klokken: 'klokkwn', over: 'ovrr', kvart: 'kvarr', tyve: 'tyvr', halv: 'hakv', kort: 'korr', efter: 'eftwr', næsten: 'næstwn' },
  },
  {
    codes: ['nb', 'no', 'nn'],
    hours: ['tolv', 'ett', 'to', 'tre', 'fire', 'fem', 'seks', 'sju', 'åtte', 'ni', 'ti', 'elleve'],
    midnight: null,
    fives: ['klokken {h}', 'fem over {h}', 'ti over {h}', 'kvart over {h}', 'ti på halv {n}', 'fem på halv {n}', 'halv {n}', 'fem over halv {n}', 'ti over halv {n}', 'kvart på {n}', 'ti på {n}', 'fem på {n}'],
    justPast: 'like etter ',
    nearly: 'nesten ',
    fixes: [],
    mistakes: { tolv: 'tolb', ett: 'rtt', to: 'tp', tre: 'trw', fire: 'firw', fem: 'frm', seks: 'srks', sju: 'sji', åtte: 'åttr', ni: 'nj', ti: 'tj', elleve: 'ellrve', klokken: 'klokkwn', over: 'ovrr', kvart: 'kvarr', på: 'pq', halv: 'hakv', like: 'likr', etter: 'ettwr', nesten: 'nestwn' },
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

// Every way to get one word of a time wrong, all chosen by hand.
export function mistakes(language, time) {
  return [...time.matchAll(/\p{L}+/gu)].flatMap(({ 0: word, index }) => {
    const wrong = language.mistakes[word];
    return wrong ? [time.slice(0, index) + wrong + time.slice(index + word.length)] : [];
  });
}
