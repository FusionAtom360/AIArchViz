// SPDX-License-Identifier: MIT

#pragma once

#include "CoreMinimal.h"
#include "ArchVizSceneLoader.h"
#include "ArchVizScenePackage.h"
#include "GameFramework/Actor.h"
#include "ArchVizSpike.generated.h"

class ULightComponent;
class UPrimitiveComponent;

/**
 * One run of the S-2 ingest spike (T-402): `-ArchVizSpike=A|B|C` loads the
 * package of `-ArchVizPackage=`, checks it, replaces it with the one of
 * `-ArchVizChanged=`, writes `-ArchVizReport=` and exits. With a window it
 * also samples frame times.
 */
UCLASS()
class AArchVizSpike : public AActor
{
	GENERATED_BODY()

public:
	AArchVizSpike();
	virtual void Tick(float DeltaSeconds) override;

private:
	/** Loads a package under a new actor; sets Error on failure. */
	bool Load(const FString& PackageDir);
	void CheckCollision();
	void CheckLights();
	void SwapMaterials();
	void Reload();
	void LookAtScene();
	void Finish();

	UPROPERTY()
	TObjectPtr<AActor> Scene;

	ArchViz::FScene Parsed;
	ArchViz::FLoadResult Loaded;
	TMap<FString, UPrimitiveComponent*> Solids;
	TMap<FString, ULightComponent*> Lights;
	TSharedPtr<class FJsonObject> Report;
	FString Path;
	FString Error;
	/** Where each element was before the reload, by id. */
	TMap<FString, FVector> Before;
	TArray<double> Frames;
	double Started = 0;
	double LastFrame = 0;
	int32 Frame = 0;
};
