test("a new page comes first", ({ page }) => {
  page.locator("aside button").first().click();
  expect(page.locator("li")).toHaveCount(4);
  expect(page.locator("h2 b")).toHaveText("4");
});

test("what one writes shows in the list", ({ page }) => {
  page.locator("aside button").first().click();
  page.locator("textarea").fill("Mint came by");
  expect(page.locator("li").first()).toContainText("Mint");
  expect(page.getByText("3 words")).toBeVisible();
});

test("only the days that hold the word stay", ({ page }) => {
  page.locator("#search").fill("rained");
  expect(page.locator("li")).toHaveCount(2);
});
