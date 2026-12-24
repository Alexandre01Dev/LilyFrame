#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Math/RandomStream.h"
#include "RulesExample.generated.h"

class FLilyFramePage;

/** The rules of a fight, written in Froglet (Content/Rules) and called by the game: put one in a level, and read the log. */
UCLASS()
class ARulesExample : public AActor
{
	GENERATED_BODY()

public:
	/** The damage of one strike, by the rules. */
	UFUNCTION(BlueprintCallable, Category = "Rules")
	int32 Strike(int32 Power, int32 Armor);

protected:
	virtual void BeginPlay() override;

private:
	TSharedPtr<FLilyFramePage> Rules;
	/** (The same seed gives the same fight.) */
	FRandomStream Random = FRandomStream(7);
};
