#include "RulesExample.h"

#include "LilyFramePage.h"

void ARulesExample::BeginPlay()
{
	Super::BeginPlay();
	Rules = FLilyFramePage::OpenScript(TEXT("Rules/rules.flet"));
	if (!Rules)
	{
		return;
	}
	Rules->Define(TEXT("random"), [this](const TArray<TSharedPtr<FJsonValue>>& Arguments)
	{
		return LilyFrame::Value(Random.RandHelper(static_cast<int32>(Arguments[0]->AsNumber())));
	});
	for (int32 Level = 1; Level <= 3; ++Level)
	{
		UE_LOG(LogTemp, Display, TEXT("Level %d, strikes: %d %d %d %d"), Level, Strike(10, 3), Strike(10, 3), Strike(10, 3), Strike(10, 3));
		Rules->CallNow(TEXT("levelUp"));
	}
}

int32 ARulesExample::Strike(int32 Power, int32 Armor)
{
	const TSharedPtr<FJsonValue> Hit = Rules ? Rules->CallNow(TEXT("strike"), LilyFrame::List(Power, Armor)) : nullptr;
	return Hit ? Hit->AsObject()->GetIntegerField(TEXT("damage")) : 0;
}
