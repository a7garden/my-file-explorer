/** 글자의 너비. 화면에 그려 보지 않고 잰다. */

let pen: CanvasRenderingContext2D | null = null;

/** `font`는 CSS의 `font`와 같은 꼴이다. */
export function widthOf(text: string, font: string): number {
  pen ??= document.createElement('canvas').getContext('2d')!;
  pen.font = font;
  return pen.measureText(text).width;
}

export const fontOf = (element: Element): string => {
  const { fontWeight, fontSize, fontFamily } = getComputedStyle(element);
  return `${fontWeight} ${fontSize} ${fontFamily}`;
};

const rulers = new Map<string, Float32Array>();
let watching = false;

/**
 * 글자마다 한 번만 재고 더해서, 이름이 아주 많아도 금방 재는 자. 화면처럼 숫자의 너비는 모두 같게 친다.
 * 글자 사이를 좁혀 놓는 것은 세지 않으므로 실제와 1, 2픽셀 다를 수 있다.
 */
export function ruler(font: string): (text: string) => number {
  // 글꼴을 다 읽기 전에 잰 것은 버린다.
  if (!watching) document.fonts.addEventListener('loadingdone', () => rulers.clear());
  watching = true;
  const known = rulers.get(font) ?? new Float32Array(0x10000);
  rulers.set(font, known);
  return (text) => {
    // Mac에서 온 이름은 한글이 자모로 풀려 있다.
    const seen = /[\u1100-\u11ff]/.test(text) ? text.normalize('NFC') : text;
    let sum = 0;
    for (let i = 0; i < seen.length; i++) {
      const code = seen.charCodeAt(i);
      sum += known[code] ||= widthOf(code >= 48 && code < 58 ? '0' : seen[i]!, font);
    }
    return sum;
  };
}
