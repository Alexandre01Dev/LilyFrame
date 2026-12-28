test("trois amis partagent 30", ({ page }) => {
    expect(page.locator("li")).toHaveCount(3);
    expect(page.locator("#together")).toHaveText("30.00");
});
