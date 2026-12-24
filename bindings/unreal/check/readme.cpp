// The README's listings in C++, where a game would have them. check.sh compiles this, once it has put each in a file of its own.

#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/HUD.h"
#include "SLilyFrameView.h"
#include "Widgets/Text/STextBlock.h"

#if __has_include("listing4.inc") || !__has_include("listing3.inc")
#error "The README has another number of listings: say here where each belongs"
#endif

struct FBag
{
	int32 PriceOf(const FString& Item) const;
	int32 Buy(const TArray<TSharedPtr<FJsonValue>>& Arguments);
};

class AMyHUD : public AHUD
{
	virtual void BeginPlay() override
	{
#include "listing1.inc"
	}

	void OpenSite(const TSharedRef<STextBlock>& Bar)
	{
#include "listing2.inc"
	}

	void OpenShop()
	{
#include "listing3.inc"
	}

	void OnHudValue(const FString& Name, const FString& Json);

	FBag* Bag;
	TArray<TSharedPtr<FJsonValue>> Items;
	double Health;
};
