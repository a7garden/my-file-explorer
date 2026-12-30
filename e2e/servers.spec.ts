/** SFTP, FTP, WebDAV 서버. 서버와 주고받는 것은 핵심에서 시험하고, 여기서는 화면이 묻고 답하는 것을 본다. */

import { expect, test, type Page } from '@playwright/test';
import type { Question } from '../src/bindings/core';
import { expectMenu, item } from './menus';
import { CONNECTIONS, HOME, SERVED, SERVER, SITE } from './sample';
import { at, calls, open, problem, row, side } from './windows';

const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const served = (more = {}) => ({ ...at(SERVER), connections: [...CONNECTIONS, { ...SERVED, ...more }] });
const PRINT = 'SHA256:uNiVztksCsDhcc0u9e8BgrJXVGDCYf4gR9qGqVx6Z1k';

/** 답할 때까지 기다리는 접속. 접속은 답을 받은 다음에야 끝난다. */
function waiting() {
  let done = (_: unknown) => {};
  let fail = (_: unknown) => {};
  const work = () => new Promise((resolve, reject) => [done, fail] = [resolve, reject]);
  return { work, done: (value: unknown = null) => done(value), fail: (error: unknown) => fail(error) };
}

test('주소에 따라 접속하는 법을 알리고, SSH 키로 들어간다', async ({ page }) => {
  await open(page, at(HOME), { add_connection: () => SERVED, choose_key: () => 'C:\\Users\\minji\\.ssh\\id_rsa' });
  await button(page, '주소 연결').click();
  for (const [address, note] of [
    ['ftp://192.168.0.20', 'FTP로 연결합니다'], ['ftps://192.168.0.20', 'FTP로 연결합니다'], ['https://nas.example/dav', 'WebDAV 주소면 폴더로 엽니다'],
    ['sftp://minji@192.168.0.20:2222/home/minji', 'SFTP로 연결합니다'],
  ] as const) {
    await field(page, '주소').fill(address);
    await expect(page.getByText(note, { exact: true })).toBeVisible();
    await expect(button(page, 'SSH 키로 로그인')).toHaveCount(address.startsWith('sftp') ? 1 : 0);
  }
  // 주소에 적은 아이디를 옮겨 적는다.
  await expect(field(page, '아이디')).toHaveValue('minji');
  // 비밀번호 위에 있는 버튼을 거치지 않고 다음 칸으로 간다.
  await field(page, '아이디').press('Tab');
  await expect(field(page, '비밀번호')).toBeFocused();
  await button(page, 'SSH 키로 로그인').click();
  await expect(field(page, '비밀번호')).toHaveCount(0);
  // 키를 고르지 않고 누르면 그 칸으로 간다.
  await button(page, '연결').last().click();
  await expect(field(page, 'SSH 키 파일')).toBeFocused();
  expect(await calls(page, 'add_connection')).toEqual([]);
  await button(page, '키 파일 고르기').click();
  await expect(field(page, 'SSH 키 파일')).toHaveValue('C:\\Users\\minji\\.ssh\\id_rsa');
  await field(page, '키의 암호').fill('열쇠말');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(await calls(page, 'add_connection')).toMatchObject([{ draft: {
    address: 'sftp://minji@192.168.0.20:2222/home/minji', readOnly: true,
    login: { guest: false, user: 'minji', password: '열쇠말', key: 'C:\\Users\\minji\\.ssh\\id_rsa', save: true },
  } }]);
});

test('서버를 믿을지 묻고, 답하면 하던 접속이 이어진다', async ({ page }) => {
  const wait = waiting();
  const { core } = await open(page, at(HOME), { add_connection: wait.work });
  const ask = async (question: Question) => {
    const { task } = (await calls(page, 'add_connection') as { task: number }[]).at(-1)!;
    core.emit({ type: 'serverAsks', data: { task, question } });
    return task;
  };
  const answers = () => calls(page, 'answer_server');
  const asked = page.getByRole('dialog').last();
  await button(page, '주소 연결').click();
  await field(page, '주소').fill('sftp://192.168.0.20');
  await field(page, '아이디').fill('minji');
  await field(page, '비밀번호').fill('1234');
  await page.keyboard.press('Enter');
  await expect(button(page, '연결하는 중')).toBeVisible();

  const task = await ask({ kind: 'newServer', fingerprint: PRINT });
  await expect(asked).toContainText('처음 연결하는 서버입니다');
  await expect(asked).toContainText(PRINT);
  await button(page, '신뢰하고 연결').click();
  await expect.poll(answers).toEqual([{ task, answer: '' }]);
  await expect(page.getByRole('dialog')).toHaveCount(1);
  await expect(field(page, '비밀번호')).toBeFocused();

  // 전과 다르면 지문을 본 다음에야 연결할 수 있고, Enter만 눌러서는 넘어가지 않는다.
  await ask({ kind: 'changedServer', fingerprint: PRINT });
  await expect(asked).toContainText('서버가 전과 다릅니다');
  await expect(asked).not.toContainText(PRINT);
  await expect(asked.getByRole('button', { name: '취소' })).toBeFocused();
  await button(page, '새 지문 확인').click();
  await expect(asked).toContainText(PRINT);
  expect(await answers()).toHaveLength(1);
  await button(page, '신뢰하고 연결').click();
  await expect.poll(answers).toHaveLength(2);

  await ask({ kind: 'code', prompt: 'Verification code: ', echo: false });
  await expect(field(page, 'Verification code')).toBeFocused();
  await page.keyboard.type('123456');
  await page.keyboard.press('Enter');
  await expect.poll(answers).toContainEqual({ task, answer: '123456' });

  await ask({ kind: 'plain', canEncrypt: true });
  await expect(asked).toContainText('암호화하지 않는 연결입니다');
  await expect(button(page, 'FTPS로 연결')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect.poll(answers).toContainEqual({ task, answer: 'encrypt' });

  // 그만두면 적던 창으로 돌아간다. 잘못 적은 것이 아니므로 까닭도 적지 않는다.
  await ask({ kind: 'unknownCertificate', fingerprint: PRINT });
  await expect(asked).toContainText('확인할 수 없는 인증서입니다');
  await expect(asked.getByRole('button', { name: '취소' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect.poll(answers).toContainEqual({ task, answer: null });
  wait.fail(problem('cancelled'));
  await expect(button(page, '연결').last()).toBeEnabled();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(field(page, '아이디')).toHaveValue('minji');
  await expect(field(page, '비밀번호')).toBeFocused();
});

test('SSH 키의 암호가 틀리면 그 까닭을 적고, 비밀번호로 바꾸어 들어갈 수 있다', async ({ page }) => {
  let tries = 0;
  await open(page, { ...at(HOME), connections: [{ ...SERVED, live: false }] }, {
    list_dir: ({ path }: { path: string }) => (path.startsWith(SERVER) && tries < 2 ? Promise.reject(problem('loginNeeded', SERVER, '키의 암호가 필요합니다')) : []),
    log_in: () => (++tries < 2 ? Promise.reject(problem('wrongPassword', null, '키의 암호가 맞지 않거나, SSH 키 파일이 아닙니다')) : null),
  });
  await side(page, '집 서버').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('집 서버에 로그인');
  await expect(page.getByRole('alert')).toHaveText('키의 암호가 필요합니다');
  await expect(field(page, 'SSH 키 파일')).toHaveValue(SERVED.key!);
  await expect(button(page, '손님으로 접속')).toHaveCount(0);
  await field(page, '키의 암호').fill('틀린 것');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toHaveText('키의 암호가 맞지 않거나, SSH 키 파일이 아닙니다');
  await button(page, '비밀번호로 로그인').click();
  await field(page, '비밀번호').fill('1234');
  await page.keyboard.press('Enter');
  await expect(dialog).toHaveCount(0);
  expect(((await calls(page, 'log_in')) as { draft: object }[]).map(({ draft }) => draft)).toMatchObject([{ key: SERVED.key, password: '틀린 것' }, { key: null, password: '1234' }]);
});

test('서버의 폴더에서는 여기에서 할 수 있는 것만 메뉴에 나온다', async ({ page }) => {
  await open(page, served());
  await expect(page.locator('.crumbs button')).toHaveText(['집 서버']);
  const sends: [string, string[]] = ['다른 폴더로', ['이동', '복사', '모아 두기', '고른 것으로 새 폴더']];
  const often = ['잘라내기', '복사', '이름 변경', '삭제'];
  await row(page, '일기.txt').click({ button: 'right' });
  await expectMenu(page, ['메모장으로 열기', '미리보기', ['다른 프로그램', ['메모장으로 열기', 'Visual Studio Code로 열기', '다른 프로그램 고르기']], '내려받기', sends, '주소 복사'], often);
  await row(page, '백업.tar.gz').click({ button: 'right' });
  await expect(item(page, '주소 복사')).toBeVisible();
  for (const gone of ['압축 풀기', '폴더처럼 열기', '속성', 'Windows 메뉴']) await expect(item(page, gone)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await row(page, 'Website').click({ button: 'right' });
  await expect(item(page, '열기')).toBeVisible();
  for (const gone of ['압축하기', '터미널에서 열기', '폴더 정리', '속성', 'Windows 메뉴']) await expect(item(page, gone)).toHaveCount(0);
  await page.keyboard.press('Escape');

  // 여러 개의 이름은 하나씩 바꾼다.
  await row(page, '일기.txt').click();
  await row(page, 'Website').click({ modifiers: ['Control'] });
  await page.keyboard.press('F2');
  await expect(page.locator('.toast')).toContainText('서버에 있는 것은 하나씩 바꿀 수 있습니다');
  // 휴지통이 없으므로 늘 묻고 지운다.
  await page.keyboard.press('Delete');
  await expect(page.getByRole('dialog')).toContainText('삭제');
  expect(await calls(page, 'trash')).toEqual([]);
});

test('큰 파일은 내려받기 전에 묻고, 여는 데 오래 걸리면 그만둘 수 있다', async ({ page }) => {
  const wait = waiting();
  await open(page, served(), { open: wait.work });
  await row(page, '사용 설명서.pdf').click();
  await page.keyboard.press('Space');
  await expect(page.locator('.preview')).toContainText('44MB를 내려받아야 볼 수 있습니다');
  expect(await calls(page, 'preview_file')).toEqual([]);
  await page.locator('.preview').getByRole('button', { name: '미리보기 불러오기' }).click();
  await expect.poll(async () => (await calls(page, 'preview_file') as { path: string }[]).map(({ path }) => path)).toContain(`${SERVER}/사용 설명서.pdf`);
  await page.keyboard.press('Escape');

  await row(page, '백업.tar.gz').dblclick();
  await expect(page.locator('.toast')).toContainText('‘백업.tar.gz’를 받는 중');
  await page.locator('.toast').getByRole('button', { name: '취소' }).click();
  const [asked] = await calls(page, 'open') as { id: number; path: string }[];
  expect(asked!.path).toBe(`${SERVER}/백업.tar.gz`);
  await expect.poll(() => calls(page, 'cancel')).toContainEqual({ id: asked!.id });
  wait.fail(problem('cancelled'));
  await expect(page.locator('.toast')).toHaveCount(0);
});

test('서버에서 연 파일을 고치면 올릴지 묻고, 그사이 서버의 것도 바뀌었으면 한 번 더 묻는다', async ({ page }) => {
  let changed = true;
  const { core } = await open(page, served(), {
    send_edited: ({ anyway }: { anyway: boolean }) => (changed && !anyway ? Promise.reject(problem('changed')) : void (changed = false)),
  });
  const edited = (id: string, name: string) => core.emit({ type: 'edited', data: { id, name, path: `${SERVER}/${name}` } });
  const dialog = page.getByRole('dialog');
  edited('a', '일기.txt');
  await expect(dialog).toContainText('‘일기.txt’를 고쳤습니다');
  await expect(dialog).toContainText(`${SERVER}/일기.txt`);
  // 둘을 고쳤으면 차례로 묻는다. 묻는 동안 또 저장해도 한 번만 묻는다.
  edited('b', '사용 설명서.pdf');
  edited('a', '일기.txt');
  await button(page, '올리기').click();
  await expect(dialog).toContainText('그사이 서버의 파일도 바뀌었습니다');
  await page.keyboard.press('Enter');
  await expect(dialog).toContainText('그사이 서버의 파일도 바뀌었습니다');
  await button(page, '그래도 올리기').click();
  await expect(dialog).toContainText('‘사용 설명서.pdf’를 고쳤습니다');
  await button(page, '올리지 않기').click();
  await expect(dialog).toHaveCount(0);
  expect(await calls(page, 'send_edited')).toEqual([{ id: 'a', anyway: false }, { id: 'a', anyway: true }]);
  expect(await calls(page, 'leave_edited')).toEqual([{ id: 'b' }]);
});

test('다른 이름으로 저장해 둔 것을 다운로드로 옮겼으면, 시작할 때 알리고 어디 있는지 보여 준다', async ({ page }) => {
  await open(page, { ...at(SITE), brought: [`${HOME}\\Downloads\\설치 안내.pdf`], updated: true });
  const toast = page.locator('.toast');
  await expect(toast).toContainText('‘설치 안내.pdf’를 다운로드로 옮겼습니다');
  await toast.getByRole('button', { name: '폴더에서 보기' }).click();
  await expect(row(page, '설치 안내.pdf')).toHaveAttribute('aria-selected', 'true');
});
