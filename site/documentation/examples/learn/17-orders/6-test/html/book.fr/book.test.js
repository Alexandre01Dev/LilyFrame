test("une nouvelle commande vient en dernier", ({ page }) => {
  page.locator("#who").fill("Mint");
  page.locator("form button").first().click();
  page.getByText("Ajouter").click();
  expect(page.locator("li")).toHaveCount(4);
  expect(page.locator("li").last()).toContainText("Mint");
});

test("personne ne commande sans un nom", ({ page }) => {
  page.locator("form button").first().click();
  page.getByText("Ajouter").click();
  expect(page.getByText("Dites pour qui.")).toBeVisible();
  expect(page.locator("li")).toHaveCount(3);
});

test("un pot prêt quitte l’étagère", ({ page }) => {
  expect(page.locator("section b").first()).toHaveText("3");
  page.locator("li button").first().click();
  expect(page.locator("section b").first()).toHaveText("1");
});
