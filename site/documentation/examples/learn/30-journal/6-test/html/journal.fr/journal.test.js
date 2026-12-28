test("une nouvelle page vient en premier", ({ page }) => {
  page.locator("aside button").first().click();
  expect(page.locator("li")).toHaveCount(4);
  expect(page.locator("h2 b")).toHaveText("4");
});

test("ce que l’on écrit se voit dans la liste", ({ page }) => {
  page.locator("aside button").first().click();
  page.locator("textarea").fill("Mint est passé");
  expect(page.locator("li").first()).toContainText("Mint");
  expect(page.getByText("3 mots")).toBeVisible();
});

test("seuls les jours qui ont le mot restent", ({ page }) => {
  page.locator("#search").fill("plu");
  expect(page.locator("li")).toHaveCount(2);
});
