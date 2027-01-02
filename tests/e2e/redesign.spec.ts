/**
 * The settings redesign (BRIEF 15c) in the real window. A picture cannot show motion, so the moves are measured while
 * they happen: pages push and pop as on iOS, switches and segments squish, the large title shrinks away as a page
 * scrolls, reduced motion leaves only fades, and every page fits the window of a 1280x720 screen.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { ElectronApplication, Locator, Page } from '@playwright/test';
import { Resvg } from '@resvg/resvg-js';
import { expect, launchApp, pageFor, projectRoot, test } from './fixtures';

/** The screenshots side by side, three to a row, at half their size. */
function sheet(pictures: Buffer[]): Buffer {
  const [width, height] = [510, 312];
  const images = pictures.map(
    (png, at) =>
      `<image x="${(at % 3) * (width + 6)}" y="${Math.floor(at / 3) * (height + 6)}" width="${width}" height="${height}" href="data:image/png;base64,${png.toString('base64')}"/>`,
  );
  const [across, down] = [3 * (width + 6), Math.ceil(pictures.length / 3) * (height + 6)];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${across}" height="${down}">${images.join('')}</svg>`;
  return new Resvg(svg).render().asPng();
}

/** The page that is shown; during a push the one on its way out is still there, hidden from readers. */
const SHOWN = '#settings-panel > div > div:not([aria-hidden])';

async function openSettings(app: ElectronApplication): Promise<Page> {
  await app.evaluate(() => {
    const hooks = (
      globalThis as unknown as {
        __beekeeper: { ctx: { openers: { openSettings: (section?: string) => void } } };
      }
    ).__beekeeper;
    hooks.ctx.openers.openSettings('general');
  });
  const page = await pageFor(app, 'settings');
  await expect(page.getByRole('heading', { level: 1, name: 'General' })).toBeVisible();
  return page;
}

interface Frame {
  /** Left edge from the stage's, in widths of the stage. */
  x: number;
  opacity: number;
  leaving: boolean;
}

/** Clicks a section of the rail and records every page of the stack, frame by frame, until the move is over. */
async function move(page: Page, section: string): Promise<Frame[]> {
  return page.evaluate(async (id) => {
    const stage = document.querySelector('#settings-panel > div') as HTMLElement;
    const frames: Frame[] = [];
    (document.getElementById(`settings-tab-${id}`) as HTMLElement).click();
    const until = performance.now() + 900;
    await new Promise<void>((done) => {
      const record = () => {
        const left = stage.getBoundingClientRect().left;
        for (const child of stage.children) {
          frames.push({
            x: (child.getBoundingClientRect().left - left) / stage.clientWidth,
            opacity: Number(getComputedStyle(child).opacity),
            leaving: child.getAttribute('aria-hidden') === 'true',
          });
        }
        if (performance.now() < until) requestAnimationFrame(record);
        else done();
      };
      requestAnimationFrame(record);
    });
    return frames;
  }, section);
}

const entering = (frames: Frame[]) => frames.filter((frame) => !frame.leaving);
const leaving = (frames: Frame[]) => frames.filter((frame) => frame.leaving);
const width = (element: Locator) => element.evaluate((node) => node.getBoundingClientRect().width);

test('settings pages push and pop as on iOS, and reduced motion leaves only fades', async () => {
  const launched = await launchApp();
  try {
    const page = await openSettings(launched.app);

    // Down the rail: the new page comes in from the right, the old one moves left and dims.
    const pushed = await move(page, 'voice');
    expect(Math.max(...entering(pushed).map((f) => f.x))).toBeGreaterThan(0.5);
    expect(entering(pushed).at(-1)?.x).toBeCloseTo(0, 1);
    expect(Math.min(...leaving(pushed).map((f) => f.x))).toBeLessThan(-0.1);
    expect(Math.min(...leaving(pushed).map((f) => f.opacity))).toBeLessThan(0.9);

    // Up the rail: back again, the other way.
    const popped = await move(page, 'general');
    expect(Math.max(...leaving(popped).map((f) => f.x))).toBeGreaterThan(0.5);
    expect(Math.min(...entering(popped).map((f) => f.x))).toBeLessThan(-0.1);
    expect(entering(popped).at(-1)?.x).toBeCloseTo(0, 1);

    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'General' })).toBeVisible();
    const faded = await move(page, 'voice');
    expect(Math.max(...faded.map((f) => Math.abs(f.x)))).toBeLessThan(0.01);
    expect(Math.min(...leaving(faded).map((f) => f.opacity))).toBeLessThan(0.9);
  } finally {
    await launched.close();
  }
});

test('switches and segments squish under a press, and the large title shrinks away on scroll', async () => {
  const launched = await launchApp();
  try {
    const page = await openSettings(launched.app);

    const segment = page.getByRole('radio', { name: 'Imperial' });
    const segmentWidth = await width(segment);
    await segment.hover();
    await page.mouse.down();
    await expect.poll(() => width(segment)).toBeLessThan(segmentWidth * 0.97);
    await page.mouse.up();

    await page.getByRole('tab', { name: 'Privacy', exact: true }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Privacy' })).toBeVisible();
    const toggle = page.locator(`${SHOWN} [role="switch"]:not([disabled])`).first();
    const knob = toggle.locator('span');
    const knobWidth = await width(knob);
    await toggle.hover();
    await page.mouse.down();
    await expect.poll(() => width(knob)).toBeGreaterThan(knobWidth * 1.15);
    await page.mouse.up();

    await page.getByRole('tab', { name: 'Voice', exact: true }).click();
    const title = page.getByRole('heading', { level: 1, name: 'Voice' });
    await expect(title).toBeVisible();
    await title.evaluate((node) => {
      let scroller = node.parentElement;
      while (scroller && scroller.scrollHeight <= scroller.clientHeight) {
        scroller = scroller.parentElement;
      }
      if (scroller) scroller.scrollTop = 240;
    });
    const opacity = (element: Locator) =>
      element.evaluate((node) => Number(getComputedStyle(node).opacity));
    await expect.poll(() => opacity(title)).toBeLessThan(0.1);
    await expect.poll(() => opacity(page.locator(`${SHOWN} .bk-page-bar`))).toBeGreaterThan(0.9);
  } finally {
    await launched.close();
  }
});

test('every settings page fits the window of a 1280x720 screen, its preview in view', async () => {
  test.setTimeout(180_000);
  const launched = await launchApp();
  try {
    const page = await openSettings(launched.app);
    // The window that preferences.rs asks for, as a 1280x720 work area with its taskbar leaves it.
    await page.setViewportSize({ width: 1020, height: 624 });
    const tabs = await page.getByRole('tab').allInnerTexts();
    const pictures: Buffer[] = [];
    for (const tab of tabs) {
      await page.getByRole('tab', { name: tab, exact: true }).click();
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      await page.waitForTimeout(600);
      pictures.push(await page.screenshot());
      const overflow = await page.evaluate((selector) => {
        const shown = document.querySelector(selector);
        const root = document.documentElement;
        return {
          window: root.scrollWidth - root.clientWidth,
          page: shown ? shown.scrollWidth - shown.clientWidth : -1,
        };
      }, SHOWN);
      expect(overflow, tab).toEqual({ window: 0, page: 0 });
      if (['Appearance', 'Voice', 'AI'].includes(tab)) {
        const preview = page.getByRole('figure').first();
        await expect(preview, tab).toBeInViewport({ ratio: 1 });
      }
    }
    // One picture of them all, as he will see them: the CI keeps only so many.
    mkdirSync(join(projectRoot, 'ci-out', 'shots'), { recursive: true });
    writeFileSync(join(projectRoot, 'ci-out', 'shots', 'settings-pages.png'), sheet(pictures));
  } finally {
    await launched.close();
  }
});
