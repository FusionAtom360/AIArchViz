// SPDX-License-Identifier: MIT

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "ArchVizHostGameMode.generated.h"

/**
 * Loads the Scene Package named by `-ArchVizPackage=<folder>` behind the
 * loading screen (T-605). With `-ArchVizReport=<file>` it loads at once, writes
 * what it loaded, in UE centimeters, and exits. The player walks the loaded
 * package as `AArchVizPawn`.
 */
UCLASS()
class AArchVizHostGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	AArchVizHostGameMode();

	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;

protected:
	virtual void BeginPlay() override;
};
