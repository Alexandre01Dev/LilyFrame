test("a new order comes last", ({ page }) => {
  page.locator("#who").fill("Mint");
  page.locator("form button").first().click();
  page.getByText("Add the order").click();
  expect(page.locator("li")).toHaveCount(4);
  expect(page.locator("li").last()).toContainText("Mint");
});

test("nobody orders without a name", ({ page }) => {
  page.locator("form button").first().click();
  page.getByText("Add the order").click();
  expect(page.getByText("Say who it is for.")).toBeVisible();
  expect(page.locator("li")).toHaveCount(3);
});

test("a jar that is ready leaves the shelf", ({ page }) => {
  expect(page.locator("section b").first()).toHaveText("3");
  page.locator("li button").first().click();
  expect(page.locator("section b").first()).toHaveText("1");
});
