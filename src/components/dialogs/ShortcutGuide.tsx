/** 단축키 안내. F1이나 더보기에서 연다. */

import { SHORTCUTS } from '../../lib/shortcuts';
import { closeDialog } from '../../state/ui';
import { Button } from '../parts';
import { Dialog } from './Dialog';

export function ShortcutGuide() {
  return (
    <Dialog wide title="단축키 안내" footer={<Button kind="primary" autoFocus onClick={closeDialog}>닫기</Button>}>
      <div className="guide">
        {SHORTCUTS.map(({ title, items }) => (
          <section key={title}>
            <h3>{title}</h3>
            <dl>
              {items.map(({ what, keys }) => (
                <div key={what}>
                  <dt>{what}</dt>
                  <dd>{keys.map((key) => <kbd key={key}>{key}</kbd>)}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </Dialog>
  );
}
