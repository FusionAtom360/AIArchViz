// SPDX-License-Identifier: MIT

#include "ArchVizLoadCommon.h"

#include "Components/SceneComponent.h"
#include "GameFramework/Actor.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace ArchViz
{
	bool ReadScene(const FString& PackageDir, FScene& Out, FString& Error)
	{
		const FString SceneFile = PackageDir / TEXT("scene.json");
		FString Json;
		if (!FFileHelper::LoadFileToString(Json, *SceneFile))
		{
			Error = FString::Printf(TEXT("cannot read %s"), *SceneFile);
			return false;
		}
		return ParseScene(Json, Out, Error);
	}

	void Attach(AActor& Owner, USceneComponent& Component, const FVector& At)
	{
		if (!Owner.GetRootComponent())
		{
			USceneComponent* Root = NewObject<USceneComponent>(&Owner);
			Owner.SetRootComponent(Root);
			Root->RegisterComponent();
		}
		Component.SetMobility(EComponentMobility::Movable);
		Component.SetupAttachment(Owner.GetRootComponent());
		Component.SetRelativeLocation(At);
		Component.RegisterComponent();
		Owner.AddInstanceComponent(&Component);
	}

	void PlaceFiducials(AActor& Owner, const FScene& Scene, FLoadResult& Out)
	{
		for (const FFiducial& Fiducial : Scene.Fiducials)
		{
			USceneComponent* Component = NewObject<USceneComponent>(&Owner);
			Attach(Owner, *Component, Fiducial.Position);
			Out.Fiducials.Add(Fiducial.Name, Component);
		}
	}
}
