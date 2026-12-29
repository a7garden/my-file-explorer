import { Dialog as Radix } from 'radix-ui';
import type { LucideIcon } from 'lucide-react';
import { useLayoutEffect, useRef, type FormEvent, type ReactNode, type Ref, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { fadeAway, play, useLeave } from '../../lib/motion';
import { returnFocus } from '../../state/shown';
import { closeDialog } from '../../state/ui';
import { Button } from '../parts';

interface Props {
  title: string;
  body?: string;
  icon?: LucideIcon;
  children?: ReactNode;
  footer?: ReactNode;
  onClose?: () => void;
  /** Enter를 누르거나 주요 버튼을 눌렀을 때 */
  onSubmit?: () => void;
  /** 열리면 커서를 둘 곳. 없으면 `autoFocus`가 붙은 것이나 맨 처음 것 */
  start?: RefObject<HTMLElement | null>;
  /** 적던 것이 있으므로 바깥을 잘못 눌러도 닫지 않고, 살짝 움직여 기다리고 있다고 알린다. */
  keep?: boolean;
  /** 다른 입력 창 위에 뜨는 창 */
  top?: boolean;
  /** 긴 줄을 읽어야 하는 창 */
  wide?: boolean;
}

const NUDGE = [{ scale: 1 }, { scale: 1.02 }, { scale: 1 }];

interface Shown {
  box: RefObject<HTMLElement | null>;
  close: () => void;
  /** 이 창에서 마지막으로 쓰던 칸 */
  used: HTMLElement | null;
}

/** 지금 떠 있는 창. 맨 위의 것이 뒤에 온다. 위의 창이 잇달아 바뀌는 사이에도 어느 창의 차례인지 여기서 안다. */
const shown: Shown[] = [];

export function Dialog({ title, body, icon: Icon, children, footer, onClose = closeDialog, onSubmit, start, keep, top, wide }: Props) {
  const box = useLeave<HTMLFormElement>();
  const me = useRef<Shown>({ box, close: onClose, used: null });
  useLayoutEffect(() => {
    me.current.close = onClose;
  }, [onClose]);
  useLayoutEffect(() => {
    const mine = me.current;
    shown.push(mine);
    return () => void shown.splice(shown.indexOf(mine), 1);
  }, []);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // 겹쳐 뜬 창에서 누른 것이 아래 창까지 올라가지 않게 한다.
    event.stopPropagation();
    onSubmit?.();
  };
  return (
    <Radix.Root open onOpenChange={(open) => !open && onClose()}>
      <Radix.Portal>
        <Radix.Content
          asChild
          aria-describedby={undefined}
          onOpenAutoFocus={(event) => {
            if (!start?.current) return;
            event.preventDefault();
            start.current.focus();
          }}
          onEscapeKeyDown={(event) => {
            // 위에 막 뜬 창을 닫으려던 것이면 그 창만 닫는다.
            const last = shown.at(-1);
            if (!last || last === me.current) return;
            event.preventDefault();
            last.close();
          }}
          onPointerDownOutside={(event) => {
            const frame = (event.detail.originalEvent.target as Element).closest('.title-space, .window-buttons');
            if (!keep && !frame) return;
            event.preventDefault();
            // 창을 옮기거나 내리려고 누른 것이다.
            if (!frame) play(box.current, NUDGE);
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            // 아래에 창이 있으면 거기서 쓰던 칸으로 돌아간다.
            const under = shown.at(-1);
            if (!under) return returnFocus();
            if (under.box.current?.contains(document.activeElement)) return;
            const { box, used } = under;
            (used?.isConnected && !used.matches(':disabled') ? used : box.current?.querySelector<HTMLElement>('input, button'))?.focus();
          }}
        >
          <form
            ref={box} className="dialog" data-top={top ? '' : undefined} data-wide={wide ? '' : undefined} onSubmit={submit}
            onFocus={({ currentTarget, target }) => currentTarget.contains(target) && (me.current.used = target)}
          >
            <header data-icon={Icon ? '' : undefined}>
              {Icon && <Icon size={20} strokeWidth={1.5} />}
              <div>
                <Radix.Title>{title}</Radix.Title>
                {body && <p>{body}</p>}
              </div>
            </header>
            {children && <div className="dialog-body">{children}</div>}
            {footer && <footer>{footer}</footer>}
          </form>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export const Cancel = ({ onClick = closeDialog, ref }: { onClick?: () => void; ref?: Ref<HTMLButtonElement> }) =>
  <Button ref={ref} onClick={onClick}>취소</Button>;

/** 입력 창 뒤를 어둡게 덮는 막. 창이 다른 창으로 바뀌어도 막은 그대로 남아 깜빡이지 않는다. */
export const Scrim = ({ top }: { top?: boolean }) =>
  createPortal(<div ref={fadeAway} className="scrim" data-top={top ? '' : undefined} />, document.body);
