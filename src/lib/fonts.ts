/** 문서에 쓰인 글꼴이 이 컴퓨터에 있는지 알아봄 */

const known = new Map<string, Promise<boolean>>();

/** 이름은 파일에 적힌 `HYSMyeongJo-Medium`도, 고를 때 보이는 `HY신명조`도 됨 */
export function isInstalled(name: string): Promise<boolean> {
  let found = known.get(name);
  if (!found) known.set(name, (found = look(name.replace(/["\\]/g, ''))));
  return found;
}

async function look(name: string): Promise<boolean> {
  try {
    await new FontFace('있는지 보기', `local("${name}")`).load();
    return true;
  } catch {
    return differs(name);
  }
}

let pen: CanvasRenderingContext2D | null = null;
const SAMPLE = 'mwil 0123 가나다 힣뷁';

/** 고를 때 보이는 이름에는 위의 방법이 통하지 않을 수 있음. 없는 글꼴이면 뒤에 적은 것과 너비가 같음 */
function differs(name: string): boolean {
  pen ??= document.createElement('canvas').getContext('2d')!;
  const width = (family: string) => {
    pen!.font = `40px ${family}`;
    return pen!.measureText(SAMPLE).width;
  };
  return ['monospace', 'serif'].some((usual) => width(`"${name}", ${usual}`) !== width(usual));
}
