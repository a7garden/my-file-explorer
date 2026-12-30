/** 쪽을 ‘1-3, 5’처럼 적은 글. 쪽은 1부터 센다. */

/** 사이를 잇는 여러 가지 줄. 물결표도 많이 쓴다. */
const DASH = /\s*[-‐-―~∼〜−]\s*/g;

/** 적은 쪽을 앞에서부터 한 번씩만 센다. `problem`은 고쳐 적어야 하는 까닭이다. ‘5-’처럼 아직 덜 적은 것은 적은 데까지만 본다. */
export function readPages(text: string, count: number): { pages: number[]; problem: string | null } {
  const pages = new Set<number>();
  let problem: string | null = null;
  const words = text.normalize('NFKC').replace(DASH, '-').replace(/(\d)\s*(?:쪽|페이지|p)/gi, '$1').split(/[\s,.、·]+/).filter(Boolean);
  for (const word of words) {
    const [, from, to] = /^(\d*)(?:-(\d*))?$/.exec(word) ?? [];
    if (from === undefined) problem ??= '‘1-3, 5’처럼 적어 주세요';
    const ends = [from, to].filter(Boolean).map(Number);
    if (!ends.length) continue;
    const [first, last] = [Math.min(...ends), Math.max(...ends)];
    if (last > count) problem ??= `${count}쪽까지 있습니다`;
    else if (first < 1) problem ??= '1쪽부터 있습니다';
    for (let page = Math.max(first, 1); page <= Math.min(last, count); page++) pages.add(page);
  }
  return { pages: [...pages].sort((a, b) => a - b), problem };
}

/** 이어지는 쪽은 묶어 적는다. `[1, 2, 3, 5]`는 ‘1-3, 5’ */
export function writePages(pages: Iterable<number>): string {
  const runs: [number, number][] = [];
  for (const page of [...pages].sort((a, b) => a - b)) {
    const last = runs.at(-1);
    if (last?.[1] === page - 1) last[1] = page;
    else runs.push([page, page]);
  }
  return runs.map(([from, to]) => (from === to ? `${from}` : `${from}-${to}`)).join(', ');
}

/** 이보다 길게 고르면 이름에 다 적지 않는다. */
const ROOM = 20;

/** 빼낸 쪽을 담을 파일의 이름. ‘계약서 1-3, 5쪽.pdf’ */
export function pagesName(stem: string, pages: number[]): string {
  const text = writePages(pages);
  return `${stem} ${text && text.length <= ROOM ? `${text}쪽` : '일부'}.pdf`;
}
