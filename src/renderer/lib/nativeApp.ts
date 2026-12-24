/**
 * Whether the page is built for the Rust app (native/ui/vite.config.mjs sets it). That app has no Circle to Search, no
 * settings window and cannot hear with the small offline model, so its pages do not offer them.
 */
export const inNativeApp = (): boolean => import.meta.env.VITE_NATIVE === '1';
