import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { AppearanceSection } from '@renderer/settings/sections/AppearanceSection';
import {
  clearToasts,
  makeInfo,
  makeView,
  renderWithController,
  startController,
} from './support';

afterEach(clearToasts);

describe('Appearance section', () => {
  it('chooses an accent color from the palette, each by its name, and sends one patch for it', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<AppearanceSection />, h.controller);

    const group = screen.getByRole('radiogroup', { name: 'Accent color' });
    expect(group).not.toHaveAccessibleDescription();
    const names = within(group)
      .getAllByRole('radio')
      .map((radio) => (radio.closest('label') as HTMLElement).textContent);
    expect(names).toEqual(['Sky', 'Deep sky', 'Honey', 'Teal', 'Green', 'Graphite', 'Custom']);
    expect(within(group).getByRole('radio', { name: 'Sky' })).toBeChecked();
    expect(screen.queryByRole('textbox', { name: 'Custom accent color' })).toBeNull();

    await user.click(within(group).getByRole('radio', { name: 'Green' }));

    expect(h.inputsOf('settings:update')).toEqual([{ general: { accent: 'green' } }]);
    await waitFor(() => expect(within(group).getByRole('radio', { name: 'Green' })).toBeChecked());
    expect(h.main.view.general.accent).toBe('green');
    h.stop();
  });

  it('marks the chosen accent with a check as well as its color', async () => {
    const h = await startController({
      view: makeView((view) => {
        view.general.accent = 'teal';
      }),
    });
    renderWithController(<AppearanceSection />, h.controller);
    const swatch = (id: string): HTMLElement => screen.getByTestId(`swatch-${id}`);
    expect(swatch('teal').querySelector('svg')).not.toBeNull();
    expect(swatch('sky').querySelector('svg')).toBeNull();
    expect(swatch('teal')).toHaveStyle({ backgroundColor: '#14b8a6' });
    h.stop();
  });

  it('takes a typed accent color when the field is left, writes it in the form that is kept, and refuses what is no color', async () => {
    const user = userEvent.setup();
    const h = await startController({
      view: makeView((view) => {
        view.general.accent = 'custom';
      }),
    });
    renderWithController(<AppearanceSection />, h.controller);

    const field = screen.getByRole('textbox', { name: 'Custom accent color' });
    expect(field).toHaveValue('#2a74d9');
    await user.clear(field);
    await user.type(field, '#12A');
    // Nothing is sent while the digits are being typed.
    expect(h.inputsOf('settings:update')).toEqual([]);
    await user.type(field, 'B34');
    await user.tab();
    await waitFor(() =>
      expect(h.inputsOf('settings:update')).toEqual([{ general: { accentCustom: '#12ab34' } }]),
    );

    await user.clear(field);
    await user.type(field, 'blue');
    await user.tab();
    expect(await screen.findByRole('alert')).toHaveTextContent('for example #2a74d9');
    expect(field).toHaveAttribute('aria-invalid', 'true');
    expect(h.inputsOf('settings:update')).toHaveLength(1);
    h.stop();
  });

  it('paints the accent that app:info says when the window starts', async () => {
    const h = await startController({ info: makeInfo({ accent: '#2ea96b' }) });
    await waitFor(() =>
      expect(document.documentElement.style.getPropertyValue('--bk-accent')).toBe('#2ea96b'),
    );
    h.stop();
    document.documentElement.removeAttribute('style');
  });

  it('paints the accent that the main process says when the choice is made, over the colors of the theme', async () => {
    const h = await startController();
    renderWithController(<AppearanceSection />, h.controller);
    h.emit('theme:changed', { theme: 'dark', accent: '#2ea96b', seq: 2 });
    expect(document.documentElement.style.getPropertyValue('--bk-accent')).toBe('#2ea96b');
    h.emit('theme:changed', { theme: 'dark', accent: '#5bb8ff', seq: 3 });
    expect(document.documentElement.style.getPropertyValue('--bk-accent')).toBe('');
    h.stop();
  });
});
