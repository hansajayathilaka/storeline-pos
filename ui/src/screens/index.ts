import { registerScreens } from '../lib/shell/registry';

/**
 * The screen registry. A later slice adds its screens here (one `load` per screen);
 * the shell, menu and palette need no change. Menu entries without a registered screen
 * open the "coming in a later prototype slice" panel.
 */
registerScreens([
  {
    id: 'dashboard',
    titleKey: 'screen.dashboard',
    closable: false,
    load: () => import('./f18-reports/DashboardScreen.svelte'),
  },
]);
