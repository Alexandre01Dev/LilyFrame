test("trois amis partagent 30", ({ page }) => {
    expect(page.locator("li")).toHaveCount(3);
    expect(page.locator("#together")).toHaveText("30.00");
});

test("un ami de plus arrive", ({ page }) => {
    page.locator("#more").click();
    expect(page.locator("li")).toHaveCount(4);
    expect(page.locator("li").last()).toContainText("7.50");
    expect(page.locator("#together")).toHaveText("30.00");
});

test("10 pour trois", ({ page }) => {
    page.locator("#new").click();
    page.locator("#total").fill("10");
    expect(page.locator("#together")).toHaveText("10.00");
});
