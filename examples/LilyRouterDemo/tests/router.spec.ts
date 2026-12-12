import { test, expect } from '@playwright/test';

test('router: guard, params, back, not found', async ({ page }) => {
  await expect(page.locator('main h1')).toHaveText('Accueil');
  await expect(page.locator('#who')).toHaveText('visiteur');
  await page.getByText('Réservations').first().click();
  await expect(page.locator('main h1')).toHaveText('Connexion');
  await page.locator('main #sign-in').click();
  await expect(page.locator('main h1')).toHaveText('Réservations');
  await expect(page.locator('#who')).toHaveText('ada');
  await page.getByText('Réservation 42, onglet lignes').click();
  await expect(page.locator('main #title')).toHaveText('Réservation 42');
  await expect(page.locator('main #tab')).toHaveText('Onglet : lignes');
  await page.locator('main #back').click();
  await expect(page.locator('main h1')).toHaveText('Réservations');
  await page.getByText('Documentation').click();
  await expect(page.locator('main #doc')).toHaveText('Page : guide/routeur');
  await page.getByText('Lien cassé').click();
  await expect(page.locator('main h1')).toHaveText('Introuvable');
  await expect(page.locator('main p')).toContainText('/nulle-part');
});
