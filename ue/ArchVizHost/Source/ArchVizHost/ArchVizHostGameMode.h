// SPDX-License-Identifier: MIT

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "ArchVizHostGameMode.generated.h"

/**
 * Loads the Scene Package named by `-ArchVizPackage=<folder>`. With
 * `-ArchVizReport=<file>` it also writes what it loaded, in UE centimeters,
 * and exits.
 */
UCLASS()
class AArchVizHostGameMode : public AGameModeBase
{
	GENERATED_BODY()

protected:
	virtual void BeginPlay() override;
};
