test("three friends share 30", ({ page }) => {
    expect(page.locator("li")).toHaveCount(3);
    expect(page.locator("#together")).toHaveText("30.00");
});

test("one more friend comes", ({ page }) => {
    page.locator("#more").click();
    expect(page.locator("li")).toHaveCount(4);
    expect(page.locator("li").last()).toContainText("7.50");
    expect(page.locator("#together")).toHaveText("30.00");
});

test("10 for three", ({ page }) => {
    page.locator("#new").click();
    page.locator("#total").fill("10");
    expect(page.locator("#together")).toHaveText("10.00");
});
